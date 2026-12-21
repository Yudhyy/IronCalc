#![allow(clippy::unwrap_used, clippy::panic)]

//! Data tables (What-If Analysis): a CSE array whose formula is
//! `TABLE(row_input, column_input)`. See `data_table.rs`.

use crate::expressions::types::Area;
use crate::test::util::new_empty_model;
use crate::Model;

fn area(model: &Model, range: &str) -> Area {
    let (first, last) = range.split_once(':').unwrap();
    let first = model._parse_reference(first);
    let last = model._parse_reference(last);
    Area {
        sheet: first.sheet,
        row: first.row,
        column: first.column,
        width: last.column - first.column + 1,
        height: last.row - first.row + 1,
    }
}

/// Puts the TABLE formula over the area of the results (like "C4:D6"), the
/// way a table read from an xlsx file is. TABLE cannot be typed: the API that
/// makes a table is `set_data_table`, tested at the end.
fn set_table(model: &mut Model, results: &str, formula: &str) {
    let Area {
        sheet,
        row,
        column,
        width,
        height,
    } = area(model, results);
    model
        .set_array_formula(sheet, row, column, width, height, formula)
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
fn table_cannot_be_typed() {
    // As in Excel: "That function isn't valid." The cell keeps what it had.
    let mut model = new_empty_model();
    model._set("B1", "1");
    model._set("C3", "7");
    for formula in [
        "=TABLE(,B1)",
        "=table(B1,)",
        "=1+TABLE(B1,B2)",
        "=TABLE(,B1",
        // also where it would not be evaluated
        "=IF(FALSE,TABLE(,B1),1)",
    ] {
        assert_eq!(
            model.set_user_input(0, 3, 3, formula.to_string()),
            Err("That function isn't valid.".to_string())
        );
        assert_eq!(
            model.set_user_array_formula(0, 4, 3, 2, 2, formula),
            Err("That function isn't valid.".to_string())
        );
    }
    // The word alone is fine
    model._set("D1", "=\"my table\"&B1");
    model._set("D2", "TABLE(,B1)");
    model.evaluate();
    assert_eq!(model._get_text("C3"), "7");
    assert_eq!(model._get_text("C4"), "");
    assert_eq!(texts(&model, &["D1", "D2"]), ["my table1", "TABLE(,B1)"]);
}

#[test]
fn table_inside_a_formula_is_an_error() {
    // As a formula read from a file: it cannot be typed
    let mut model = new_empty_model();
    model._set("B1", "1");
    model
        .update_cell_with_formula(0, 3, 3, "=1+TABLE(,B1)".to_string())
        .unwrap();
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

/// The selection of Excel's Data Table dialog: the formulas above the table
/// and the values to its left are in it.
fn selection_model<'a>() -> Model<'a> {
    let mut model = new_empty_model();
    model._set("A1", "5");
    model._set("A2", "1");
    model._set("C3", "=A1*10");
    model._set("D3", "=A1*A2");
    model._set("B4", "1");
    model._set("B5", "2");
    model._set("B6", "3");
    model
}

#[test]
fn set_data_table_over_the_selection() {
    let mut model = selection_model();
    let selection = area(&model, "B3:D6");
    model.set_data_table(&selection, None, Some("A1")).unwrap();
    model.evaluate();
    assert_eq!(model._get_formula("C4"), "=TABLE(,A1)");
    assert_eq!(texts(&model, &["C4", "C5", "C6"]), ["10", "20", "30"]);
    assert_eq!(texts(&model, &["D4", "D5", "D6"]), ["1", "2", "3"]);
    // The row above and the column to the left are not part of the array
    assert_eq!(model._get_formula("C3"), "=A1*10");
    assert_eq!(model._get_text("B4"), "1");
}

#[test]
fn set_data_table_with_two_inputs() {
    let mut model = selection_model();
    // The corner B3 holds the formula; the values along row 3 go into A2
    model._set("B3", "=A1*A2");
    model._set("C3", "10");
    model._set("D3", "20");
    let selection = area(&model, "B3:D6");
    // Inputs are written like references, absolute or not, any case
    model
        .set_data_table(&selection, Some("$a$2"), Some("A$1"))
        .unwrap();
    model.evaluate();
    assert_eq!(model._get_formula("C4"), "=TABLE(A2,A1)");
    assert_eq!(
        texts(&model, &["C4", "D4", "C6", "D6"]),
        ["10", "20", "30", "60"]
    );
}

#[test]
fn set_data_table_refuses_what_excel_refuses() {
    let mut model = selection_model();
    let selection = area(&model, "B3:D6");
    let invalid = Err("Input cell reference is not valid.".to_string());
    for input in ["A1:A2", "Sheet1!A1", "A", "1", "", "XFE1", "C4", "D6"] {
        assert_eq!(model.set_data_table(&selection, None, Some(input)), invalid);
        assert_eq!(model.set_data_table(&selection, Some(input), None), invalid);
    }
    assert!(model.set_data_table(&selection, None, None).is_err());
    // A row of values above and a column to the left are needed
    assert!(model
        .set_data_table(&area(&model, "B3:B6"), None, Some("A1"))
        .is_err());
    assert!(model
        .set_data_table(&area(&model, "B3:D3"), None, Some("A1"))
        .is_err());
    // within the sheet
    let mut outside = Area {
        sheet: 0,
        row: 1_048_575, // to row 1048577
        column: 2,
        width: 3,
        height: 3,
    };
    assert!(model.set_data_table(&outside, None, Some("A1")).is_err());
    outside.row = 0;
    assert!(model.set_data_table(&outside, None, Some("A1")).is_err());
    // with no overflow
    outside.row = i32::MAX - 1;
    assert!(model.set_data_table(&outside, None, Some("A1")).is_err());
    outside.width = i32::MAX;
    outside.row = 3;
    assert!(model.set_data_table(&outside, None, Some("A1")).is_err());
    outside.width = 3;
    outside.sheet = 7;
    assert!(model.set_data_table(&outside, None, Some("A1")).is_err());
    // Nothing was written
    model.evaluate();
    assert_eq!(texts(&model, &["C4", "D6"]), ["", ""]);
}

#[test]
fn set_data_table_over_an_array_is_refused() {
    // A part of another array cannot be written, as for any array
    let mut model = selection_model();
    model
        .set_user_array_formula(0, 6, 4, 2, 2, "={1,2;3,4}")
        .unwrap();
    let selection = area(&model, "B3:E7");
    assert!(model.set_data_table(&selection, None, Some("A1")).is_err());
}

#[test]
fn set_data_table_in_another_language() {
    // German: the name of TABLE and `;` between the arguments
    let mut model = Model::new_empty("model", "de", "UTC", "de").unwrap();
    model._set("A1", "5");
    model._set("C3", "=A1*10");
    model._set("B4", "1");
    model._set("B5", "2");
    let selection = area(&model, "B3:C5");
    model.set_data_table(&selection, None, Some("A1")).unwrap();
    model.evaluate();
    assert_eq!(model._get_formula("C4"), "=MEHRFACHOPERATION(;A1)");
    assert_eq!(texts(&model, &["C4", "C5"]), ["10", "20"]);
    assert_eq!(
        model.set_user_input(0, 7, 7, "=mehrfachoperation(;A1)".to_string()),
        Err("That function isn't valid.".to_string())
    );
}
