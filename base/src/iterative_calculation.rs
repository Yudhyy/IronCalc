//! # Iterative calculation
//!
//! With iterative calculation on, a circular reference is not an error: the
//! workbook is evaluated again and again, and a formula that reads a cell that
//! is still being evaluated, closing a loop, gets the value that cell held
//! after the previous iteration.
//!
//! ## Where the iterations start
//!
//! As in Excel, from the values the cells hold: the values cached in the file
//! the workbook was loaded from, or the values of the previous evaluation. So
//! a loop that does not settle carries on where it stopped (`=A1+1` grows by
//! `maximum_iterations` with every evaluation), and a loop in which any value
//! is a fixed point keeps the one it has. Excel models rely on the latter to
//! keep an input that is stored nowhere but in the loop, such as an amount
//! spread over months that adds the months up again.
//!
//! A cell with no value yet, a new formula, starts from zero. So does a cell
//! holding the `#CIRC!` of an evaluation without iteration: Excel shows a
//! circular cell as 0 when it does not iterate.
//!
//! Every iteration is a complete evaluation (`Model::evaluate_once`). The
//! iterations stop when one closed no loop, so that nothing read a previous
//! value; when no cell whose value depends on a loop changed by
//! `maximum_change` or more; or after `maximum_iterations` of them. The values
//! of the last iteration are kept, with no error.
//!
//! ## Which cells are measured
//!
//! The cells whose value depends on a loop are found as the pass runs and are
//! called tainted. A read that closes a loop taints every cell on the stack:
//! the cells on the loop and the cells waiting for them. A read of a tainted
//! cell taints the stack too. Cells that do not depend on a loop are left out,
//! so a volatile function elsewhere in the workbook (`RAND()`) does not keep the
//! iterations going.
//!
//! A cell is only ever tainted while it is on the stack, that is before it
//! stores its new value. That is when the value it held before the iteration
//! is put aside, to be compared with its new value once the pass is over.
//!
//! If a cell on the stack is tainted, so is every cell below it: they were all
//! on the stack when it was tainted. Tainting goes down from the top and stops
//! at the first cell already tainted.
//!
//! ## Changes
//!
//! Numbers change by their difference. A value that is not a number changes
//! when it is not the same any more (an error by its kind), and the change is
//! then too large for any `maximum_change`: a loop of booleans, text or errors
//! settles only when it stops changing.
//!
//! ## Limits
//!
//! A dynamic array that spills into its own loop is still `#CIRC!`: its spill
//! area can change shape from one iteration to the next.
//!
//! When a pass is abandoned for a restart (dynamic arrays only), what it stored
//! stays. A cell that the abandoned pass evaluated untainted and the next pass
//! taints has the value of this iteration put aside as its value before it, so
//! its change is measured as smaller than it is. The values are right, but the
//! iterations can stop early.

use crate::calc_result::CalcResult;
use crate::evaluation::key;
use crate::expressions::token::Error;
use crate::expressions::types::CellReferenceIndex;
use crate::model::Model;
use crate::types::{Cell, FormulaValue, IterativeCalculation};

impl Model<'_> {
    /// Evaluates the workbook again and again until the cells that depend on a
    /// loop settle. See the module documentation.
    pub(crate) fn evaluate_iteratively(&mut self, settings: &IterativeCalculation) {
        let mut restarts = 0;
        let iterations = self.iterate(settings, |model| {
            model.evaluate_once();
            restarts += model.evaluation.restarts_in_last_evaluation;
        });
        self.evaluation.restarts_in_last_evaluation = restarts;
        self.evaluation.iterations_in_last_evaluation = iterations;
    }

    /// Runs `iteration`, an evaluation of the workbook or of a part of it,
    /// again and again until the cells that depend on a loop settle, as the
    /// settings say. Returns the number of iterations. The cases of a data
    /// table iterate this way too (`data_table.rs`).
    pub(crate) fn iterate(
        &mut self,
        settings: &IterativeCalculation,
        mut iteration: impl FnMut(&mut Self),
    ) -> u32 {
        // The settings are public: whatever they hold, run at least once and
        // never more than the largest number of iterations allowed.
        let maximum_iterations = settings
            .maximum_iterations
            .clamp(1, IterativeCalculation::MAXIMUM_ITERATIONS);
        self.evaluation.iterating = true;
        let mut iterations = 0;
        while iterations < maximum_iterations {
            iterations += 1;
            self.evaluation.before_iteration.clear();
            iteration(self);
            // No read closed a loop, so nothing read a previous value: the
            // values are final.
            if self.evaluation.before_iteration.is_empty() {
                break;
            }
            let change = self.largest_change();
            // An exact fixed point has settled, even with a maximum change of 0
            if change == 0.0 || change < settings.maximum_change {
                break;
            }
        }
        self.evaluation.iterating = false;
        self.evaluation.tainted.clear();
        self.evaluation.before_iteration.clear();
        iterations
    }

    /// A read closed a loop at `cell_reference`, which is still being
    /// evaluated. It gets the value the cell held after the previous iteration,
    /// or before the first one.
    pub(crate) fn close_loop(&mut self, cell_reference: CellReferenceIndex) -> CalcResult {
        self.taint_stack();
        if self.has_no_value(cell_reference) {
            return CalcResult::Number(0.0);
        }
        self.stored_value(cell_reference)
    }

    /// A read of a cell of a CSE array whose anchor is still being evaluated
    /// closed a loop. It gets the value the cell held after the previous
    /// iteration, or before the first one. If the anchor has no value, the
    /// array is new and whatever the cell holds is left over from before it:
    /// that counts as zero.
    pub(crate) fn close_loop_at_spill_cell(
        &mut self,
        cell_reference: CellReferenceIndex,
        anchor_reference: CellReferenceIndex,
    ) -> CalcResult {
        self.taint_stack();
        if self.has_no_value(anchor_reference) {
            return CalcResult::Number(0.0);
        }
        self.stored_value(cell_reference)
    }

    /// A formula read `cell_reference`, evaluated in this pass. If its value
    /// depends on a loop, so does the value of every cell waiting for it.
    pub(crate) fn note_read(&mut self, cell_reference: CellReferenceIndex) {
        if self.evaluation.tainted.contains(&key(cell_reference)) {
            self.taint_stack();
        }
    }

    /// Taints every cell on the stack and puts aside the value it held before
    /// this iteration, if it has not been put aside yet.
    fn taint_stack(&mut self) {
        let mut newly_tainted = Vec::new();
        for cell in self.evaluation.stack.iter().rev() {
            if !self.evaluation.tainted.insert(key(*cell)) {
                break;
            }
            newly_tainted.push(*cell);
        }
        for cell in newly_tainted {
            if !self.evaluation.before_iteration.contains_key(&key(cell)) {
                let before = self.formula_value(cell);
                self.evaluation.before_iteration.insert(key(cell), before);
            }
        }
    }

    /// The largest change of a tainted cell in the last iteration.
    fn largest_change(&self) -> f64 {
        self.evaluation
            .before_iteration
            .iter()
            .map(|(&(sheet, row, column), before)| {
                let after = self.formula_value(CellReferenceIndex { sheet, row, column });
                change_between(before, &after)
            })
            // `f64::max` would drop a NaN: it is no reason to stop
            .fold(0.0, |largest, change| {
                if change.is_nan() {
                    f64::INFINITY
                } else {
                    largest.max(change)
                }
            })
    }

    /// The value stored in a formula cell, `Unevaluated` for any other cell.
    fn formula_value(&self, cell_reference: CellReferenceIndex) -> FormulaValue {
        match self.fetch_cell(cell_reference).as_deref() {
            Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) => v.clone(),
            _ => FormulaValue::Unevaluated,
        }
    }

    /// Whether a formula has no value to carry on from: it has never been
    /// evaluated, or it holds the `#CIRC!` of an evaluation without iteration.
    fn has_no_value(&self, cell_reference: CellReferenceIndex) -> bool {
        matches!(
            self.fetch_cell(cell_reference).as_deref(),
            Some(
                Cell::CellFormula {
                    v: FormulaValue::Unevaluated
                        | FormulaValue::Error {
                            ei: Error::CIRC,
                            ..
                        },
                    ..
                } | Cell::ArrayFormula {
                    v: FormulaValue::Unevaluated
                        | FormulaValue::Error {
                            ei: Error::CIRC,
                            ..
                        },
                    ..
                }
            )
        )
    }
}

/// How much a cell changed in an iteration. A cell with no value yet counts as
/// zero. A value that is not a number either stayed the same, no change, or did
/// not, a change larger than any maximum change.
fn change_between(before: &FormulaValue, after: &FormulaValue) -> f64 {
    use FormulaValue::{Boolean, Error, Number, Text, Unevaluated};
    match (before, after) {
        (Unevaluated, Unevaluated) => 0.0,
        (Number(a), Number(b)) => (a - b).abs(),
        (Unevaluated, Number(n)) | (Number(n), Unevaluated) => n.abs(),
        (Boolean(a), Boolean(b)) if a == b => 0.0,
        (Text(a), Text(b)) if a == b => 0.0,
        (Error { ei: a, .. }, Error { ei: b, .. }) if a == b => 0.0,
        _ => f64::INFINITY,
    }
}

#[cfg(test)]
mod tests {
    use super::change_between;
    use crate::expressions::token::Error;
    use crate::types::{ErrorDetails, FormulaValue};

    fn error(ei: Error, message: &str) -> FormulaValue {
        FormulaValue::Error {
            ei,
            d: Box::new(ErrorDetails {
                o: "Sheet1!A1".to_string(),
                m: message.to_string(),
            }),
        }
    }

    #[test]
    fn numbers_change_by_their_difference() {
        let change = change_between(&FormulaValue::Number(1.5), &FormulaValue::Number(-2.0));
        assert_eq!(change, 3.5);
        let change = change_between(&FormulaValue::Unevaluated, &FormulaValue::Number(-2.0));
        assert_eq!(change, 2.0);
    }

    #[test]
    fn other_values_either_stay_or_change_completely() {
        let text = |s: &str| FormulaValue::Text(s.to_string());
        assert_eq!(change_between(&text("a"), &text("a")), 0.0);
        assert_eq!(change_between(&text("a"), &text("b")), f64::INFINITY);
        assert_eq!(
            change_between(&FormulaValue::Boolean(true), &FormulaValue::Boolean(false)),
            f64::INFINITY
        );
        assert_eq!(
            change_between(&FormulaValue::Number(0.0), &FormulaValue::Boolean(false)),
            f64::INFINITY
        );
        assert_eq!(
            change_between(&FormulaValue::Unevaluated, &text("")),
            f64::INFINITY
        );
    }

    #[test]
    fn errors_are_compared_by_their_kind() {
        let before = error(Error::DIV, "Divide by 0");
        assert_eq!(change_between(&before, &error(Error::DIV, "other")), 0.0);
        assert_eq!(
            change_between(&before, &error(Error::VALUE, "Divide by 0")),
            f64::INFINITY
        );
    }
}
