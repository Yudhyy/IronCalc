//! # Iterative calculation
//!
//! With iterative calculation on, a circular reference is not an error: the
//! workbook is evaluated again and again, and a formula that reads a cell that
//! is still being evaluated, closing a loop, gets the value that cell held
//! after the previous iteration. The first iteration starts from zero.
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
use crate::expressions::types::CellReferenceIndex;
use crate::model::Model;
use crate::types::{Cell, FormulaValue, IterativeCalculation};

impl Model<'_> {
    /// Evaluates the workbook again and again until the cells that depend on a
    /// loop settle. See the module documentation.
    pub(crate) fn evaluate_iteratively(&mut self, settings: &IterativeCalculation) {
        // The settings are public: whatever they hold, run at least once and
        // never more than the largest number of iterations allowed.
        let maximum_iterations = settings
            .maximum_iterations
            .clamp(1, IterativeCalculation::MAXIMUM_ITERATIONS);
        self.forget_formula_values();
        self.evaluation.iterating = true;
        let mut restarts = 0;
        let mut iterations = 0;
        while iterations < maximum_iterations {
            iterations += 1;
            self.evaluation.before_iteration.clear();
            self.evaluate_once();
            restarts += self.evaluation.restarts_in_last_evaluation;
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
        self.evaluation.restarts_in_last_evaluation = restarts;
        self.evaluation.iterations_in_last_evaluation = iterations;
    }

    /// A read closed a loop at `cell_reference`, which is still being
    /// evaluated. It gets the value the cell held after the previous iteration.
    pub(crate) fn close_loop(&mut self, cell_reference: CellReferenceIndex) -> CalcResult {
        self.taint_stack();
        if self.is_unevaluated(cell_reference) {
            return CalcResult::Number(0.0);
        }
        self.stored_value(cell_reference)
    }

    /// A read of a cell of a CSE array whose anchor is still being evaluated
    /// closed a loop. It gets the value the cell held after the previous
    /// iteration. In the first iteration that is zero: the anchor has no value
    /// yet and whatever the cell holds is left over from before.
    pub(crate) fn close_loop_at_spill_cell(
        &mut self,
        cell_reference: CellReferenceIndex,
        anchor_reference: CellReferenceIndex,
    ) -> CalcResult {
        self.taint_stack();
        if self.is_unevaluated(anchor_reference) {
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

    fn is_unevaluated(&self, cell_reference: CellReferenceIndex) -> bool {
        matches!(
            self.fetch_cell(cell_reference).as_deref(),
            Some(
                Cell::CellFormula {
                    v: FormulaValue::Unevaluated,
                    ..
                } | Cell::ArrayFormula {
                    v: FormulaValue::Unevaluated,
                    ..
                }
            )
        )
    }

    /// Clears the values of all formulas, so that an iterative calculation
    /// always starts from zero, whatever the workbook held before. A sheet
    /// without formulas is skipped.
    fn forget_formula_values(&mut self) {
        for worksheet in &mut self.workbook.worksheets {
            if worksheet.shared_formulas.is_empty() {
                continue;
            }
            let formulas: Vec<(i32, i32)> = worksheet
                .sheet_data
                .cells()
                .filter(|(_, _, cell)| {
                    matches!(**cell, Cell::CellFormula { .. } | Cell::ArrayFormula { .. })
                })
                .map(|(row, column, _)| (row, column))
                .collect();
            for (row, column) in formulas {
                if let Some(Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. }) =
                    worksheet.sheet_data.cell_mut(row, column)
                {
                    *v = FormulaValue::Unevaluated;
                }
            }
        }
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
