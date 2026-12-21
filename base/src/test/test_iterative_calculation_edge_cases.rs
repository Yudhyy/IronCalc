#![allow(clippy::unwrap_used, clippy::panic)]

//! Edge cases of iterative calculation: values that are not numbers, the
//! limits of the settings, array formulas, volatile functions and deep loops.

use crate::cell::CellValue;
use crate::test::util::new_empty_model;
use crate::types::{Cell, FormulaValue, IterativeCalculation};
use crate::Model;

fn number(model: &Model, cell: &str) -> f64 {
    match model
        .get_cell_value_by_ref(&format!("Sheet1!{cell}"))
        .unwrap()
    {
        CellValue::Number(n) => n,
        other => panic!("expected a number in {cell}, got {other:?}"),
    }
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "expected {expected}, got {actual}"
    );
}

fn iterations(model: &Model) -> u32 {
    model.evaluation.iterations_in_last_evaluation
}

/// Stores `value` as the value of the formula in `cell` of the first sheet, as
/// if it had been cached in a file
fn cache(model: &mut Model, cell: &str, value: f64) {
    let reference = model.parse_reference(&format!("Sheet1!{cell}")).unwrap();
    let worksheet = model.workbook.worksheet_mut(0).unwrap();
    match worksheet
        .sheet_data
        .cell_mut(reference.row, reference.column)
    {
        Some(Cell::CellFormula { v, .. }) => *v = FormulaValue::Number(value),
        other => panic!("expected a formula in {cell}, got {other:?}"),
    }
}

// Where the iterations start

#[test]
fn a_loop_carries_on_from_a_value_cached_in_the_file() {
    // A1 is spread over B1 and C1 and adds them up again: any value is a
    // fixed point, and the one the cell holds is kept. Excel models do this to
    // keep an input that is only stored in the loop.
    let mut model = new_empty_model();
    model._set("A1", "=SUM(B1:C1)");
    model._set("B1", "=A1/2");
    model._set("C1", "=A1/2");
    cache(&mut model, "A1", 100.0);
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert_close(number(&model, "A1"), 100.0);
    assert_close(number(&model, "B1"), 50.0);
    assert_close(number(&model, "C1"), 50.0);
}

#[test]
fn a_new_formula_in_a_loop_starts_from_zero() {
    let mut model = new_empty_model();
    model._set("A1", "=SUM(B1:C1)");
    model._set("B1", "=A1/2");
    model._set("C1", "=A1/2");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert_close(number(&model, "A1"), 0.0);
}

#[test]
fn a_circular_error_from_before_counts_as_zero() {
    // Without iteration A1 holds #CIRC!. Turning iteration on starts it from
    // zero, as Excel, where a circular cell without iteration shows 0.
    let mut model = new_empty_model();
    model._set("A1", "=A1+1");
    model.evaluate();
    assert_eq!(model._get_text("A1"), "#CIRC!");
    model.set_iterative_calculation(true, 5, 0.001).unwrap();
    assert_close(number(&model, "A1"), 5.0);
}

// Values that are not numbers

#[test]
fn a_boolean_loop_keeps_iterating() {
    // FALSE (zero) -> TRUE -> FALSE -> ... A change of type or of a boolean
    // is a change: the loop has not settled.
    let mut model = new_empty_model();
    model._set("A1", "=NOT(A1)");
    model.set_iterative_calculation(true, 4, 0.001).unwrap();
    assert_eq!(model._get_text("A1"), "FALSE");
    assert_eq!(iterations(&model), 4);
    model.set_iterative_calculation(true, 5, 0.001).unwrap();
    assert_eq!(model._get_text("A1"), "TRUE");
}

#[test]
fn a_text_loop_reads_the_previous_text() {
    let mut model = new_empty_model();
    model._set("A1", "=A1&\"a\"");
    model.set_iterative_calculation(true, 3, 0.001).unwrap();
    // The first iteration starts from zero
    assert_eq!(model._get_text("A1"), "0aaa");
}

#[test]
fn an_error_in_a_loop_is_seen_by_the_next_iteration() {
    // zero -> #DIV/0! -> 1 -> 1
    let mut model = new_empty_model();
    model._set("A1", "=IF(ISERROR(A1),1,1/A1)");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert_close(number(&model, "A1"), 1.0);
}

#[test]
fn an_error_that_enters_a_loop_stays_in_it() {
    let mut model = new_empty_model();
    model._set("A1", "=B1+1");
    model._set("B1", "=IF(A1>3,\"done\",A1)");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert_eq!(model._get_text("A1"), "#VALUE!");
    assert_eq!(model._get_text("B1"), "#VALUE!");
    assert!(iterations(&model) < 100);
}

// Stopping

#[test]
fn an_exact_fixed_point_stops_even_with_zero_maximum_change() {
    let mut model = new_empty_model();
    model._set("A1", "=A1*0+5");
    model.set_iterative_calculation(true, 100, 0.0).unwrap();
    assert_close(number(&model, "A1"), 5.0);
    // 0 -> 5, then 5 -> 5
    assert_eq!(iterations(&model), 2);
}

#[test]
fn a_workbook_without_loops_needs_one_iteration() {
    let mut model = new_empty_model();
    model._set("A1", "=B1+1");
    model._set("B1", "2");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert_eq!(iterations(&model), 1);
}

#[test]
fn a_volatile_cell_outside_the_loop_does_not_keep_it_running() {
    let mut model = new_empty_model();
    model._set("A1", "=RAND()");
    model._set("B1", "=B1/2+1");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert!((number(&model, "B1") - 2.0).abs() < 0.01);
    assert!(
        iterations(&model) < 100,
        "took {} iterations",
        iterations(&model)
    );
}

#[test]
fn cells_that_read_a_loop_are_measured_too() {
    // B1 is not in the loop but magnifies its changes: the loop is not
    // settled while B1 still moves by more than the maximum change.
    let mut model = new_empty_model();
    model._set("A1", "=A1/2+1");
    model._set("B1", "=A1*1000000");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    let a1 = number(&model, "A1");
    assert!((a1 - 2.0).abs() < 1e-8, "A1 = {a1}");
}

#[test]
fn cells_that_read_a_loop_through_a_range_are_measured_too() {
    let mut model = new_empty_model();
    model._set("A1", "=A1/2+1");
    model._set("A2", "3");
    model._set("B1", "=SUM(A1:A2)*1000000");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    let a1 = number(&model, "A1");
    assert!((a1 - 2.0).abs() < 1e-8, "A1 = {a1}");
}

// Settings

#[test]
fn the_settings_are_validated() {
    let mut model = new_empty_model();
    model.set_iterative_calculation(true, 10, 0.5).unwrap();
    let valid = model.get_iterative_calculation();
    assert!(model.set_iterative_calculation(true, 0, 0.001).is_err());
    assert!(model.set_iterative_calculation(true, 32768, 0.001).is_err());
    assert!(model.set_iterative_calculation(true, 10, -0.1).is_err());
    assert!(model.set_iterative_calculation(true, 10, f64::NAN).is_err());
    assert!(model
        .set_iterative_calculation(true, 10, f64::INFINITY)
        .is_err());
    assert_eq!(model.get_iterative_calculation(), valid);
    // The limits themselves are valid
    model.set_iterative_calculation(true, 1, 0.0).unwrap();
    model.set_iterative_calculation(true, 32767, 0.0).unwrap();
}

#[test]
fn settings_out_of_range_are_clamped_when_evaluating() {
    // The fields are public: whatever is in them, evaluation runs at least
    // once and at most the maximum number of times.
    let mut model = new_empty_model();
    model._set("A1", "=A1+1");
    model.workbook.settings.iterative_calculation = IterativeCalculation {
        enabled: true,
        maximum_iterations: 0,
        maximum_change: f64::NAN,
    };
    model.evaluate();
    assert_close(number(&model, "A1"), 1.0);
    model
        .workbook
        .settings
        .iterative_calculation
        .maximum_iterations = u32::MAX;
    model.evaluate();
    // It carries on from 1
    assert_close(number(&model, "A1"), 32768.0);
}

// Array formulas

#[test]
fn a_cse_array_in_a_loop_reads_its_own_cells() {
    // A1:A2 holds {=B1:B2+1}, B1 reads A2. The fixed point is A2 = B2 + 1 = 11,
    // B1 = 11 and A1 = 12.
    let mut model = new_empty_model();
    model
        .set_user_array_formula(0, 1, 1, 1, 2, "=B1:B2+1")
        .unwrap();
    model._set("B1", "=A2");
    model._set("B2", "10");
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    assert_close(number(&model, "A1"), 12.0);
    assert_close(number(&model, "A2"), 11.0);
    assert_close(number(&model, "B1"), 11.0);
}

#[test]
fn a_cse_array_in_a_loop_starts_from_zero_then_from_its_own_values() {
    let mut model = new_empty_model();
    model
        .set_user_array_formula(0, 1, 1, 1, 2, "=B1:B2+1")
        .unwrap();
    model._set("B1", "=A2");
    model._set("B2", "10");
    model.set_iterative_calculation(true, 1, 0.001).unwrap();
    // One iteration of a new array: B1 reads A2 as zero
    assert_close(number(&model, "B1"), 0.0);
    assert_close(number(&model, "A2"), 11.0);
    // The next one reads the 11 that A2 holds
    model.evaluate();
    assert_close(number(&model, "B1"), 11.0);
}

#[test]
fn a_dynamic_array_that_spills_into_its_own_loop_stays_circular() {
    // A known limit: a dynamic array whose spill feeds back into its own
    // formula is reported as circular even when iterating.
    let mut model = new_empty_model();
    model._set("A1", "=SEQUENCE(2)+B1");
    model._set("B1", "=A2");
    model.set_iterative_calculation(true, 10, 0.001).unwrap();
    assert_eq!(model._get_text("A1"), "#CIRC!");
}

#[test]
fn a_dynamic_array_reading_a_loop_spills_the_settled_values() {
    let mut model = new_empty_model();
    model._set("A1", "=B1/2+10");
    model._set("B1", "=A1+5");
    model._set("C1", "=SEQUENCE(3)*A1");
    model.set_iterative_calculation(true, 100, 1e-9).unwrap();
    assert_close(number(&model, "C1"), 25.0);
    assert_close(number(&model, "C3"), 75.0);
}

// Deep loops

#[test]
fn a_loop_deeper_than_the_recursion_limit_gives_the_same_values() {
    let build = |max_depth: usize| {
        let mut model = new_empty_model();
        model.set_max_evaluation_depth(max_depth);
        model._set("A1", "=A300+1");
        for row in 2..=300 {
            model._set(&format!("A{row}"), &format!("=A{}+1", row - 1));
        }
        model.set_iterative_calculation(true, 3, 0.001).unwrap();
        (number(&model, "A1"), number(&model, "A300"))
    };
    let shallow = build(8);
    let deep = build(100_000);
    assert_eq!(shallow, deep);
    assert_close(shallow.0, 900.0);
}

#[test]
fn a_loop_through_offset_and_indirect() {
    let mut model = new_empty_model();
    model._set("A1", "=OFFSET(B1,0,0)/2+10");
    model._set("B1", "=INDIRECT(\"A1\")+5");
    model.set_iterative_calculation(true, 100, 1e-9).unwrap();
    assert_close(number(&model, "A1"), 25.0);
    assert_close(number(&model, "B1"), 30.0);
}
