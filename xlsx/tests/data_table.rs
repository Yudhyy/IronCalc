#![allow(clippy::unwrap_used, clippy::panic)]

//! Data tables (What-If Analysis) in xlsx files: `<f t="dataTable">` is read
//! as `TABLE(r1,r2)`, worked out, and written back as Excel writes it.

use std::io::{Cursor, Read};

use ironcalc::export::save_xlsx_to_writer;
use ironcalc::import::{load_from_xlsx, load_from_xlsx_bytes};
use ironcalc_base::cell::CellValue;
use ironcalc_base::expressions::types::Area;
use ironcalc_base::Model;

/// A small profit model made in Excel: the profit (D9) is the revenue, the
/// price (D2) times the volume (D3), less the cost of goods, 17.5 a unit, and
/// 20000 of G&A (D8). The two-input data table G3:K9 has the profit (F2 = D9)
/// for the prices in G2:K2 (40, then G2+5, ...), into D2, against the volumes
/// in F3:F9 (700, then F3+100, ...), into D3. Excel wrote it with dt2D="1"
/// dtr="1": in a two-input table `dtr` does not matter, r1 is the row input.
const DATA_TABLE: &str = "tests/calc_tests/data_table.xlsx";

fn number(model: &Model, row: i32, column: i32) -> f64 {
    match model.get_cell_value_by_index(0, row, column).unwrap() {
        CellValue::Number(n) => n,
        other => panic!("expected a number at ({row}, {column}), got {other:?}"),
    }
}

/// The values of the table G3:K9, row by row.
fn table_values(model: &Model) -> Vec<f64> {
    (3..=9)
        .flat_map(|row| (7..=11).map(move |column| (row, column)))
        .map(|(row, column)| number(model, row, column))
        .collect()
}

/// What the table holds for a first price (G2) and G&A (D8). Every value is a
/// multiple of 0.5: exact.
fn expected_table(first_price: f64, overheads: f64) -> Vec<f64> {
    (0..7)
        .flat_map(|i| (0..5).map(move |j| (i, j)))
        .map(|(i, j)| {
            let price = first_price + 5.0 * j as f64;
            let volume = 700.0 + 100.0 * i as f64;
            volume * (price - 17.5) - overheads
        })
        .collect()
}

fn save(model: &Model) -> Vec<u8> {
    save_xlsx_to_writer(model, Cursor::new(Vec::new()))
        .unwrap()
        .into_inner()
}

fn read_part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn two_input_table_is_worked_out() {
    let mut model = load_from_xlsx(DATA_TABLE, "en", "UTC", "en").unwrap();
    assert_eq!(table_values(&model), expected_table(40.0, 20000.0));

    // A first price of 42 moves every price of the table
    model.set_user_input(0, 2, 7, "42".to_string()).unwrap();
    model.evaluate();
    assert_eq!(table_values(&model), expected_table(42.0, 20000.0));

    // A change in the model itself reaches every case
    model.set_user_input(0, 8, 4, "21000".to_string()).unwrap();
    model.evaluate();
    assert_eq!(table_values(&model), expected_table(42.0, 21000.0));
    // and the model keeps its own price, volume and profit
    assert_eq!(
        [
            number(&model, 2, 4),
            number(&model, 3, 4),
            number(&model, 9, 4)
        ],
        [50.0, 1000.0, 11500.0]
    );

    // Back to the values of the file, back to what Excel worked out
    model.set_user_input(0, 2, 7, "40".to_string()).unwrap();
    model.set_user_input(0, 8, 4, "20000".to_string()).unwrap();
    model.evaluate();
    assert_eq!(table_values(&model), expected_table(40.0, 20000.0));
}

#[test]
fn two_input_table_round_trip() {
    let mut model = load_from_xlsx(DATA_TABLE, "en", "UTC", "en").unwrap();
    model.evaluate();
    assert_eq!(
        model.get_cell_formula(0, 3, 7).unwrap().unwrap(),
        "=TABLE(D2,D3)"
    );
    let bytes = save(&model);
    let sheet = read_part(&bytes, "xl/worksheets/sheet1.xml");
    // IronCalc writes dtr="0" for every two-input table, like Excel mostly does
    assert!(
        sheet.contains(r#"<f t="dataTable" ref="G3:K9" dt2D="1" dtr="0" r1="D2" r2="D3"/>"#),
        "the data table is not written as Excel writes it"
    );
    let reloaded = load_from_xlsx_bytes(&bytes, "home", "en", "UTC", "en").unwrap();
    assert_eq!(
        reloaded.get_cell_formula(0, 3, 7).unwrap().unwrap(),
        "=TABLE(D2,D3)"
    );
    assert_eq!(table_values(&reloaded), expected_table(40.0, 20000.0));
}

/// Two one-input tables on A1: down a column (C4:D5) and along a row (G4:H5).
fn one_input_tables<'a>() -> Model<'a> {
    let mut model = Model::new_empty("tables", "en", "UTC", "en").unwrap();
    for (cell, value) in [
        ("A1", "2"),
        // TABLE(,A1): values in B4:B5, formulas in C3:D3
        ("C3", "=A1*10"),
        ("D3", "=A1+1"),
        ("B4", "1"),
        ("B5", "3"),
        // TABLE(A1,): values in G3:H3, formulas in F4:F5
        ("G3", "4"),
        ("H3", "5"),
        ("F4", "=A1*A1"),
        ("F5", "=-A1"),
    ] {
        let reference = model.parse_reference(&format!("Sheet1!{cell}")).unwrap();
        model
            .set_user_input(0, reference.row, reference.column, value.to_string())
            .unwrap();
    }
    // The selections B3:D5 and F3:H5, as in Excel's Data Table dialog
    let selection = |column| Area {
        sheet: 0,
        row: 3,
        column,
        width: 3,
        height: 3,
    };
    model
        .set_data_table(&selection(2), None, Some("A1"))
        .unwrap();
    model
        .set_data_table(&selection(6), Some("A1"), None)
        .unwrap();
    model.evaluate();
    model
}

fn texts(model: &Model, cells: &[(i32, i32)]) -> Vec<String> {
    cells
        .iter()
        .map(|(row, column)| model.get_formatted_cell_value(0, *row, *column).unwrap())
        .collect()
}

const ONE_INPUT_CELLS: [(i32, i32); 8] = [
    (4, 3),
    (4, 4),
    (5, 3),
    (5, 4),
    (4, 7),
    (4, 8),
    (5, 7),
    (5, 8),
];

#[test]
fn one_input_tables_round_trip() {
    let model = one_input_tables();
    let expected = ["10", "2", "30", "4", "16", "25", "-4", "-5"];
    assert_eq!(texts(&model, &ONE_INPUT_CELLS), expected);

    let bytes = save(&model);
    let sheet = read_part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains(r#"<f t="dataTable" ref="C4:D5" dt2D="0" dtr="0" r1="A1"/>"#));
    assert!(sheet.contains(r#"<f t="dataTable" ref="G4:H5" dt2D="0" dtr="1" r1="A1"/>"#));

    let mut reloaded = load_from_xlsx_bytes(&bytes, "home", "en", "UTC", "en").unwrap();
    assert_eq!(
        reloaded.get_cell_formula(0, 4, 3).unwrap().unwrap(),
        "=TABLE(,A1)"
    );
    assert_eq!(
        reloaded.get_cell_formula(0, 4, 7).unwrap().unwrap(),
        "=TABLE(A1,)"
    );
    reloaded.evaluate();
    assert_eq!(texts(&reloaded, &ONE_INPUT_CELLS), expected);
}

#[test]
fn deleted_input_round_trip() {
    let mut model = one_input_tables();
    // Deleting row 1 deletes A1, the input of both tables
    model.delete_rows(0, 1, 1).unwrap();
    model.evaluate();
    assert_eq!(
        model.get_cell_formula(0, 3, 3).unwrap().unwrap(),
        "=TABLE(,#REF!)"
    );
    assert_eq!(model.get_formatted_cell_value(0, 3, 3).unwrap(), "#REF!");

    let bytes = save(&model);
    let sheet = read_part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains(r#"<f t="dataTable" ref="C3:D4" dt2D="0" dtr="0" del1="1"/>"#));

    let reloaded = load_from_xlsx_bytes(&bytes, "home", "en", "UTC", "en").unwrap();
    assert_eq!(
        reloaded.get_cell_formula(0, 3, 3).unwrap().unwrap(),
        "=TABLE(,#REF!)"
    );
}
