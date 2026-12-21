//! Making a data table the way Excel's Data Table dialog (Data → What-If
//! Analysis) does. TABLE itself cannot be typed: in Excel "That function isn't
//! valid." A table read from an xlsx file, or one moved with its cells, is
//! written with [`Model::set_array_formula`]; other content moved, pasted or
//! filled with [`Model::set_input`]. A copy of a table holds its values.

use crate::expressions::parser::contains_function;
use crate::expressions::types::{Area, CellReferenceIndex, CellReferenceRC};
use crate::expressions::utils::{
    is_valid_column_number, is_valid_row, number_to_column, parse_reference_a1,
};
use crate::functions::Function;
use crate::model::Model;
use crate::types::Cell;

/// What Excel says when TABLE is typed in a formula
const TABLE_CANNOT_BE_TYPED: &str = "That function isn't valid.";
const INVALID_INPUT: &str = "Input cell reference is not valid.";
const INVALID_SELECTION: &str = "The selection is not valid: a data table needs at least \
     2 x 2 cells of the sheet, a row and a column around its results.";

impl<'a> Model<'a> {
    /// Makes a data table over `selection`, as Excel's Data Table dialog does.
    ///
    /// The first row of the selection and its first column hold what the
    /// table works out, the rest of it gets the results: an array formula
    /// `TABLE(row_input, column_input)`.
    ///  * With a `column_input` only, each value down the first column is put in
    ///    that cell, and the formulas along the first row are worked out.
    ///  * With a `row_input` only, each value along the first row is put in it,
    ///    and the formulas down the first column are worked out.
    ///  * With both, the values of the first row go into `row_input`, those of
    ///    the first column into `column_input`, for the formula in the corner.
    ///
    /// An input is a cell of the same sheet, like "B3" or "$B$3", outside the
    /// results. As in Excel, both inputs may be the same cell, and an input may
    /// be in the first row or column of the selection. Nothing is evaluated: the table is worked out by
    /// [`Model::evaluate`].
    ///
    /// ```rust
    /// # use ironcalc_base::Model;
    /// # use ironcalc_base::expressions::types::Area;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut model = Model::new_empty("model", "en", "UTC", "en")?;
    /// model.set_user_input(0, 1, 1, "5".to_string())?; // A1
    /// model.set_user_input(0, 3, 3, "=A1*10".to_string())?; // C3
    /// model.set_user_input(0, 4, 2, "1".to_string())?; // B4
    /// model.set_user_input(0, 5, 2, "2".to_string())?; // B5
    /// // B3:C5: A1 takes the values in B4:B5, C3 is worked out for each one
    /// let selection = Area { sheet: 0, row: 3, column: 2, width: 2, height: 3 };
    /// model.set_data_table(&selection, None, Some("A1"))?;
    /// model.evaluate();
    /// assert_eq!(model.get_formatted_cell_value(0, 5, 3)?, "20");
    /// assert_eq!(model.get_cell_formula(0, 4, 3)?, Some("=TABLE(,A1)".to_string()));
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_data_table(
        &mut self,
        selection: &Area,
        row_input: Option<&str>,
        column_input: Option<&str>,
    ) -> Result<(), String> {
        let (results, formula) = self.data_table_formula(selection, row_input, column_input)?;
        self.set_array_formula(
            results.sheet,
            results.row,
            results.column,
            results.width,
            results.height,
            &formula,
        )
    }

    /// The area of the results of a data table over `selection`, and its
    /// TABLE formula in the language of the model.
    pub(crate) fn data_table_formula(
        &self,
        selection: &Area,
        row_input: Option<&str>,
        column_input: Option<&str>,
    ) -> Result<(Area, String), String> {
        let invalid = || INVALID_SELECTION.to_string();
        if selection.width < 2 || selection.height < 2 {
            return Err(invalid());
        }
        let last_row = selection.row.checked_add(selection.height - 1);
        let last_column = selection.column.checked_add(selection.width - 1);
        let in_the_sheet = is_valid_row(selection.row)
            && last_row.is_some_and(is_valid_row)
            && is_valid_column_number(selection.column)
            && last_column.is_some_and(is_valid_column_number);
        if !in_the_sheet {
            return Err(invalid());
        }
        let results = Area {
            sheet: selection.sheet,
            row: selection.row + 1,
            column: selection.column + 1,
            width: selection.width - 1,
            height: selection.height - 1,
        };
        let row_input = row_input
            .map(|input| input_cell(input, &results))
            .transpose()?;
        let column_input = column_input
            .map(|input| input_cell(input, &results))
            .transpose()?;
        if row_input.is_none() && column_input.is_none() {
            return Err(INVALID_INPUT.to_string());
        }
        let formula = format!(
            "=TABLE({},{})",
            row_input.unwrap_or_default(),
            column_input.unwrap_or_default()
        );
        let context = CellReferenceRC {
            sheet: self.workbook.worksheet(selection.sheet)?.get_name(),
            row: results.row,
            column: results.column,
        };
        Ok((
            results,
            self.internal_formula_to_display(&formula, &context),
        ))
    }

    /// Refuses a formula with TABLE in it, typed in (sheet, row, column). Any
    /// other value is fine.
    pub(crate) fn refuse_typed_table(
        &mut self,
        sheet: u32,
        row: i32,
        column: i32,
        value: &str,
    ) -> Result<(), String> {
        let Some(formula) = self.formula_without_prefix(value) else {
            return Ok(());
        };
        // Only a formula that has the name of TABLE in it needs parsing
        let name = self.language.functions.table.to_lowercase();
        if !formula.to_lowercase().contains(&name) {
            return Ok(());
        }
        let node = self.parse_user_formula(sheet, row, column, formula)?;
        if contains_function(&node, &|kind| *kind == Function::Table) {
            return Err(TABLE_CANNOT_BE_TYPED.to_string());
        }
        Ok(())
    }

    /// What a copy of (sheet, row, column) holds if it is in a data table:
    /// its value, as in Excel, since TABLE cannot be pasted.
    pub(crate) fn data_table_value_to_copy(
        &self,
        sheet: u32,
        row: i32,
        column: i32,
    ) -> Option<String> {
        let cell = self.workbook.worksheet(sheet).ok()?.cell(row, column)?;
        let (row, column) = match cell.as_ref() {
            Cell::SpillCell { a, .. } => *a,
            _ => (row, column),
        };
        self.data_table_area(CellReferenceIndex { sheet, row, column })?;
        Some(cell.get_localized_text(&self.workbook.shared_strings, self.locale, self.language))
    }
}

/// An input cell as the dialog takes it: one cell of the sheet of the table
/// ("A1", "$B$2", in any case), outside the results. It is written in TABLE
/// without `$`, as Excel does.
fn input_cell(input: &str, results: &Area) -> Result<String, String> {
    let invalid = || INVALID_INPUT.to_string();
    let reference = parse_reference_a1(&input.trim().to_uppercase()).ok_or_else(invalid)?;
    let (row, column) = (reference.row, reference.column);
    let in_results = (results.row..results.row + results.height).contains(&row)
        && (results.column..results.column + results.width).contains(&column);
    if in_results {
        return Err(invalid());
    }
    let column = number_to_column(column).ok_or_else(invalid)?;
    Ok(format!("{column}{row}"))
}
