#![allow(clippy::unwrap_used)]

use crate::expressions::types::Area;
use crate::test::user_model::util::new_empty_user_model;
use crate::UserModel;

/// A1 = 5, C3 = A1*10, and the values 1 and 2 in B4:B5.
fn model_with_a_table<'a>() -> UserModel<'a> {
    let mut model = new_empty_user_model();
    model.set_user_input(0, 1, 1, "5").unwrap();
    model.set_user_input(0, 3, 3, "=A1*10").unwrap();
    model.set_user_input(0, 4, 2, "1").unwrap();
    model.set_user_input(0, 5, 2, "2").unwrap();
    let selection = Area {
        sheet: 0,
        row: 3,
        column: 2,
        width: 2,
        height: 3,
    };
    model.set_data_table(&selection, None, Some("A1")).unwrap();
    model
}

fn table(model: &UserModel) -> [String; 2] {
    [
        model.get_formatted_cell_value(0, 4, 3).unwrap(),
        model.get_formatted_cell_value(0, 5, 3).unwrap(),
    ]
}

#[test]
fn set_data_table_undo_redo() {
    let mut model = model_with_a_table();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A1)");
    assert_eq!(table(&model), ["10", "20"]);

    model.undo().unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "");
    assert_eq!(table(&model), ["", ""]);

    model.redo().unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A1)");
    assert_eq!(table(&model), ["10", "20"]);
}

#[test]
fn table_follows_the_model() {
    let mut model = model_with_a_table();
    model.set_user_input(0, 3, 3, "=A1*100").unwrap();
    assert_eq!(table(&model), ["100", "200"]);
}

#[test]
fn typed_table_is_refused_and_not_recorded() {
    let mut model = new_empty_user_model();
    assert_eq!(
        model.set_user_input(0, 1, 2, "=TABLE(,A1)"),
        Err("That function isn't valid.".to_string())
    );
    assert!(model
        .set_user_array_formula(0, 1, 2, 1, 2, "=TABLE(,A1)")
        .is_err());
    assert!(!model.can_undo());
}

#[test]
fn copying_a_table_pastes_its_values() {
    // As in Excel: TABLE cannot be pasted
    let mut model = model_with_a_table();
    model.set_selected_cell(4, 3).unwrap();
    model.set_selected_range(4, 3, 5, 3).unwrap();
    let copy = model.copy_to_clipboard().unwrap();
    model.set_selected_cell(4, 5).unwrap();
    model
        .paste_from_clipboard(0, (4, 3, 5, 3), &copy.data, false)
        .unwrap();
    assert_eq!(model.get_cell_content(0, 4, 5).unwrap(), "10");
    assert_eq!(model.get_cell_content(0, 5, 5).unwrap(), "20");
}

#[test]
fn cutting_the_input_moves_it_in_the_table() {
    let mut model = model_with_a_table();
    model.set_selected_cell(1, 1).unwrap();
    let cut = model.copy_to_clipboard().unwrap();
    model.set_selected_cell(10, 1).unwrap();
    model
        .paste_from_clipboard(0, (1, 1, 1, 1), &cut.data, true)
        .unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A10)");
    assert_eq!(table(&model), ["10", "20"]);

    model.undo().unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A1)");
    model.redo().unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A10)");
    assert_eq!(table(&model), ["10", "20"]);
}

#[test]
fn moving_the_rows_of_a_table() {
    // Rows 3 to 5 hold the whole table: they go down by 3
    let mut model = model_with_a_table();
    model.move_rows_action(0, 3, 3, 3).unwrap();
    assert_eq!(model.get_cell_content(0, 7, 3).unwrap(), "=TABLE(,A1)");
    assert_eq!(
        [
            model.get_formatted_cell_value(0, 7, 3).unwrap(),
            model.get_formatted_cell_value(0, 8, 3).unwrap(),
        ],
        ["10", "20"]
    );
}

#[test]
fn a_new_table_over_a_table_replaces_it() {
    let mut model = model_with_a_table();
    model.set_user_input(0, 2, 1, "7").unwrap();
    let selection = Area {
        sheet: 0,
        row: 3,
        column: 2,
        width: 2,
        height: 3,
    };
    model.set_data_table(&selection, None, Some("A2")).unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A2)");
    // C3 = A1*10 does not read A2
    assert_eq!(table(&model), ["50", "50"]);

    model.undo().unwrap();
    assert_eq!(model.get_cell_content(0, 4, 3).unwrap(), "=TABLE(,A1)");
    assert_eq!(table(&model), ["10", "20"]);
}

#[test]
fn content_that_is_not_typed_is_not_refused() {
    // Filling from the first cell of a table and pasting text with TABLE in it
    // do not fail half-way: TABLE is refused only where it is typed. What they
    // write is a formula that is not a table: #VALUE!
    let mut model = model_with_a_table();
    let first_cell = Area {
        sheet: 0,
        row: 4,
        column: 3,
        width: 1,
        height: 1,
    };
    model.auto_fill_columns(&first_cell, 5).unwrap();
    assert_eq!(model.get_formatted_cell_value(0, 4, 5).unwrap(), "#VALUE!");

    let target = Area {
        sheet: 0,
        row: 10,
        column: 1,
        width: 1,
        height: 1,
    };
    model.set_selected_cell(10, 1).unwrap();
    model.paste_csv_string(&target, "=TABLE(,A1)").unwrap();
    assert_eq!(model.get_formatted_cell_value(0, 10, 1).unwrap(), "#VALUE!");
    // and the table is as it was
    assert_eq!(table(&model), ["10", "20"]);
}
