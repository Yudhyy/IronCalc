#![allow(clippy::unwrap_used, clippy::panic)]

//! Data tables (What-If Analysis): a CSE array whose formula is
//! `TABLE(row_input, column_input)`. See `data_table.rs`.

use crate::test::util::new_empty_model;
use crate::Model;

/// Puts a data table over `area` (like "C4:D6") with the given TABLE formula.
fn set_table(model: &mut Model, area: &str, formula: &str) {
    let (first, last) = area.split_once(':').unwrap();
    let first = model._parse_reference(first);
    let last = model._parse_reference(last);
    model
        .set_user_array_formula(
            first.sheet,
            first.row,
            first.column,
            last.column - first.column + 1,
            last.row - first.row + 1,
            formula,
        )
        .unwrap();
}

fn texts(model: &Model, cells: &[&str]) -> Vec<String> {
    cells.iter().map(|cell| model._get_text(cell)).collect()
}

/// `TABLE(,A1)`: the values go down the column to the left of the table, the
/// formulas along the row above it, one result column per formula.
fn column_input_model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    model._set("A1", "5");
    model._set("C3", "=A1*10");
    model._set("D3", "=A1+100");
    model._set("B4", "1");
    model._set("B5", "2");
    model._set("B6", "3");
    set_table(&mut model, "C4:D6", "=TABLE(,A1)");
    model
}

#[test]
fn column_input_table() {
    let mut model = column_input_model();
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5", "C6"]), ["10", "20", "30"]);
    assert_eq!(texts(&model, &["D4", "D5", "D6"]), ["101", "102", "103"]);
    // The model itself is as it was
    assert_eq!(texts(&model, &["A1", "C3", "D3"]), ["5", "50", "105"]);
}

#[test]
fn row_input_table() {
    // `TABLE(A1,)`: the values go along the row above, the formulas down the
    // column to the left.
    let mut model = new_empty_model();
    model._set("A1", "7");
    model._set("C3", "1");
    model._set("D3", "2");
    model._set("E3", "3");
    model._set("B4", "=A1*2");
    model._set("B5", "=A1^2");
    set_table(&mut model, "C4:E5", "=TABLE(A1,)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "D4", "E4"]), ["2", "4", "6"]);
    assert_eq!(texts(&model, &["C5", "D5", "E5"]), ["1", "4", "9"]);
    assert_eq!(texts(&model, &["A1", "B4", "B5"]), ["7", "14", "49"]);
}

#[test]
fn two_variable_table() {
    // `TABLE(A1,A2)`: the row values go into A1, the column values into A2,
    // and the formula is in the corner.
    let mut model = new_empty_model();
    model._set("A1", "1");
    model._set("A2", "1");
    model._set("B3", "=A1*A2+A1");
    model._set("C3", "1");
    model._set("D3", "2");
    model._set("E3", "3");
    model._set("B4", "10");
    model._set("B5", "20");
    set_table(&mut model, "C4:E5", "=TABLE(A1,A2)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "D4", "E4"]), ["11", "22", "33"]);
    assert_eq!(texts(&model, &["C5", "D5", "E5"]), ["21", "42", "63"]);
    assert_eq!(texts(&model, &["A1", "A2", "B3"]), ["1", "1", "2"]);
}

#[test]
fn table_formula_is_shown_like_excel() {
    let mut model = column_input_model();
    model.evaluate();
    assert_eq!(model._get_formula("C4"), "=TABLE(,A1)");
}

#[test]
fn input_cell_holding_a_formula_keeps_it() {
    // Like WACC in a valuation model: the input cell is computed, and the
    // table replaces its value, not its formula.
    let mut model = new_empty_model();
    model._set("A1", "2");
    model._set("A2", "=A1*3");
    model._set("C3", "=A2+1");
    model._set("B4", "10");
    model._set("B5", "20");
    set_table(&mut model, "C4:C5", "=TABLE(,A2)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5"]), ["11", "21"]);
    assert_eq!(model._get_formula("A2"), "=A1*3");
    assert_eq!(texts(&model, &["A2", "C3"]), ["6", "7"]);
}

#[test]
fn input_read_through_a_range() {
    // SUM reads a row of constants straight from the sheet, without looking
    // at each cell on its own: the substituted value must be there too.
    let mut model = new_empty_model();
    model._set("A1", "1");
    model._set("B1", "10");
    model._set("C1", "100");
    model._set("C3", "=SUM(A1:C1)");
    model._set("B4", "2");
    model._set("B5", "3");
    set_table(&mut model, "C4:C5", "=TABLE(,A1)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5"]), ["112", "113"]);
    assert_eq!(model._get_text("C3"), "111");
}

#[test]
fn formulas_outside_the_table_keep_their_values() {
    let mut model = column_input_model();
    model._set("F1", "=A1*3");
    model._set("F2", "=C3+D3");
    model.evaluate();
    assert_eq!(texts(&model, &["F1", "F2"]), ["15", "155"]);
}

#[test]
fn text_values() {
    let mut model = new_empty_model();
    model._set("A1", "x");
    model._set("C3", "=A1&\"!\"");
    model._set("B4", "first");
    model._set("B5", "=\"sec\"&\"ond\"");
    set_table(&mut model, "C4:C5", "=TABLE(,A1)");
    let strings_before = model.workbook.shared_strings.len();
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5"]), ["first!", "second!"]);
    assert_eq!(texts(&model, &["A1", "C3"]), ["x", "x!"]);
    // What the table put in A1 for a while leaves nothing behind
    assert_eq!(model.workbook.shared_strings.len(), strings_before);
}

#[test]
fn empty_value_reads_as_empty() {
    let mut model = new_empty_model();
    model._set("A1", "4");
    model._set("C3", "=IF(ISBLANK(A1),\"blank\",A1)");
    model._set("B4", "1");
    // B5 is empty
    set_table(&mut model, "C4:C5", "=TABLE(,A1)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5"]), ["1", "blank"]);
}

#[test]
fn errors_stay_in_their_cell() {
    let mut model = new_empty_model();
    model._set("A1", "1");
    model._set("C3", "=1/A1");
    model._set("B4", "0");
    model._set("B5", "4");
    set_table(&mut model, "C4:C5", "=TABLE(,A1)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5"]), ["#DIV/0!", "0.25"]);
    assert_eq!(model._get_text("C3"), "1");
}

#[test]
fn table_follows_changes() {
    let mut model = column_input_model();
    model.evaluate();
    model._set("B5", "7");
    model._set("C3", "=A1*1000");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5", "C6"]), ["1000", "7000", "3000"]);
    assert_eq!(texts(&model, &["D4", "D5", "D6"]), ["101", "107", "103"]);
}

#[test]
fn formula_reading_the_table_sees_its_new_values() {
    let mut model = column_input_model();
    model._set("G1", "=SUM(C4:C6)");
    model.evaluate();
    assert_eq!(model._get_text("G1"), "60");
    // The table changes: whatever reads it sees the change in the same evaluation
    model._set("B6", "30");
    model.evaluate();
    assert_eq!(model._get_text("C6"), "300");
    assert_eq!(model._get_text("G1"), "330");
}

#[test]
fn dynamic_array_in_the_model() {
    // A spill that grows in one case of the table is gone again afterwards.
    let mut model = new_empty_model();
    model._set("A1", "3");
    model._set("H1", "=SEQUENCE(A1)");
    model._set("C3", "=COUNT(H1:H20)");
    model._set("B4", "7");
    model._set("B5", "2");
    set_table(&mut model, "C4:C5", "=TABLE(,A1)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5"]), ["7", "2"]);
    assert_eq!(
        texts(&model, &["H1", "H2", "H3", "H4", "H7"]),
        ["1", "2", "3", "", ""]
    );
    assert_eq!(model._get_text("C3"), "3");
}

#[test]
fn with_iterative_calculation() {
    let mut model = column_input_model();
    model.set_iterative_calculation(true, 100, 0.001).unwrap();
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5", "C6"]), ["10", "20", "30"]);
    assert_eq!(texts(&model, &["A1", "C3"]), ["5", "50"]);
}

#[test]
fn inserting_a_row_moves_the_input() {
    let mut model = column_input_model();
    model.evaluate();
    model.insert_rows(0, 1, 1).unwrap();
    model.evaluate();
    assert_eq!(model._get_formula("C5"), "=TABLE(,A2)");
    assert_eq!(texts(&model, &["C5", "C6", "C7"]), ["10", "20", "30"]);
}

#[test]
fn table_without_an_input() {
    let mut model = new_empty_model();
    model._set("C3", "=1");
    model._set("B4", "1");
    set_table(&mut model, "C4:C4", "=TABLE(,)");
    model.evaluate();
    assert_eq!(model._get_text("C4"), "#VALUE!");
}

#[test]
fn table_with_no_room_for_its_values() {
    // In the first column there is no column to the left for the values
    let mut model = new_empty_model();
    model._set("A2", "1");
    set_table(&mut model, "A3:A4", "=TABLE(,B1)");
    model.evaluate();
    assert_eq!(texts(&model, &["A3", "A4"]), ["#REF!", "#REF!"]);
}

#[test]
fn table_outside_an_array_formula() {
    let mut model = new_empty_model();
    model._set("B1", "1");
    model._set("C3", "=TABLE(,B1)");
    model.evaluate();
    assert_eq!(model._get_text("C3"), "#VALUE!");
}

fn number(model: &Model, cell: &str) -> f64 {
    match model
        .get_cell_value_by_ref(&format!("Sheet1!{cell}"))
        .unwrap()
    {
        crate::cell::CellValue::Number(n) => n,
        other => panic!("expected a number in {cell}, got {other:?}"),
    }
}

#[test]
fn loop_in_an_iterative_workbook() {
    // B1 settles at twice A1. Each case of the table iterates like the
    // workbook does, instead of giving #CIRC!.
    let mut model = new_empty_model();
    model._set("A1", "1");
    model._set("B1", "=B1*0.5+A1");
    model._set("C3", "=B1");
    model._set("B4", "2");
    model._set("B5", "4");
    set_table(&mut model, "C4:C5", "=TABLE(,A1)");
    model.set_iterative_calculation(true, 100, 1e-9).unwrap();
    model.evaluate();
    for (cell, expected) in [("C4", 4.0), ("C5", 8.0), ("B1", 2.0), ("C3", 2.0)] {
        let actual = number(&model, cell);
        assert!((actual - expected).abs() < 1e-6, "{cell}: {actual}");
    }
}

#[test]
fn input_beyond_the_used_area_read_by_a_whole_column() {
    // A20 is empty, below everything else in column A: a whole-column read
    // must still see the values the table puts there.
    let mut model = new_empty_model();
    model._set("A1", "1");
    model._set("C3", "=SUM(A:A)");
    model._set("B4", "10");
    model._set("B5", "20");
    set_table(&mut model, "C4:C5", "=TABLE(,A20)");
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "C5", "C3"]), ["11", "21", "1"]);
    assert_eq!(model._get_text("A20"), "");
}
