Raw API Reference
-----------------

The raw API (:class:`Model`) is a low level API. Nothing is evaluated
automatically: call :meth:`Model.evaluate` after making changes, otherwise the
workbook may be in an inconsistent state. There is no undo/redo history and no
diffs are produced. It is faster and more flexible than the user API, but
easier to get wrong.

Conventions are the same as in the user API: 0-based ``sheet`` indexes,
1-based ``row`` and ``column`` indexes, dictionaries for complex values and
:class:`WorkbookError` on invalid input.

Evaluation and persistence
^^^^^^^^^^^^^^^^^^^^^^^^^^

.. method:: Model.evaluate()

   Evaluates the workbook. Call this after each batch of changes.

.. method:: Model.save_to_xlsx(file: str)
.. method:: Model.save_to_icalc(file: str)
.. method:: Model.to_xlsx() -> bytes

   Returns the workbook as bytes in xlsx format.

.. method:: Model.to_bytes() -> bytes

Setting values
^^^^^^^^^^^^^^

.. method:: Model.set_user_input(sheet: int, row: int, column: int, value: str)

   Sets the input of a cell as a user would type it: ``"3.5"`` is a number,
   ``"Hello"`` a string, ``"=A1*2"`` a formula.

.. method:: Model.update_cell_with_text(sheet: int, row: int, column: int, value: str)

   Sets a string value without input parsing (``"123"`` stays a string).

.. method:: Model.update_cell_with_number(sheet: int, row: int, column: int, value: float)
.. method:: Model.update_cell_with_bool(sheet: int, row: int, column: int, value: bool)
.. method:: Model.update_cell_with_formula(sheet: int, row: int, column: int, formula: str)
.. method:: Model.set_user_array_formula(sheet, row, column, width, height, formula: str)

   Sets an array (spill) formula covering ``width`` x ``height`` cells.

.. method:: Model.set_data_table(sheet, start_row, start_column, end_row, end_column, row_input: str | None = None, column_input: str | None = None)

   Makes a data table (What-If Analysis) over the selection, as Excel's Data
   Table dialog does. The first row and the first column of the selection hold
   what the table works out, the rest of it gets the results: the array formula
   ``TABLE(row_input, column_input)``.

   * With a ``column_input`` only, each value down the first column is put in
     that cell, and the formulas along the first row are worked out.
   * With a ``row_input`` only, each value along the first row is put in it, and
     the formulas down the first column are worked out.
   * With both, the values of the first row go into ``row_input``, those of the
     first column into ``column_input``, for the formula in the corner.

   An input is a cell of the same sheet, like ``"B3"`` or ``"$B$3"``, outside
   the results. Invalid inputs, or a selection smaller than 2 x 2, raise
   :class:`WorkbookError`. TABLE itself cannot be typed: a formula with TABLE
   given to ``set_user_input`` or ``set_user_array_formula`` raises
   :class:`WorkbookError`. The cells of a table are copied as their values.
   Nothing is evaluated: call :meth:`Model.evaluate`. Data tables are read from and saved to xlsx.

.. method:: Model.clear_cell_contents(sheet: int, row: int, column: int)

   Clears the content of a single cell, keeping the formatting.

.. method:: Model.range_clear_contents(sheet, start_row, start_column, end_row, end_column)
.. method:: Model.range_clear_all(sheet, start_row, start_column, end_row, end_column)

Getting values
^^^^^^^^^^^^^^

.. method:: Model.get_cell_value(sheet: int, row: int, column: int)

   Returns the value of a cell as a native Python value: ``None``, ``str``,
   ``float`` or ``bool``.

.. method:: Model.get_cell_value_by_ref(cell_ref: str)

   Same, with a reference like ``"Sheet1!C4"``.

.. method:: Model.get_formatted_cell_value(sheet: int, row: int, column: int) -> str

   Returns the value formatted with the cell's number format (i.e. ``"$5.75"``).

.. method:: Model.get_cell_content(sheet: int, row: int, column: int) -> str

   Returns the content as seen in the editor: the formula if there is one, the
   raw value otherwise.

.. method:: Model.get_cell_formula(sheet: int, row: int, column: int) -> str | None
.. method:: Model.get_cell_type(sheet: int, row: int, column: int) -> CellType
.. method:: Model.is_empty_cell(sheet: int, row: int, column: int) -> bool
.. method:: Model.get_all_cells() -> list[tuple[int, int, int]]

   Returns all non-empty cells as ``(sheet, row, column)`` tuples.

.. method:: Model.get_sheet_dimensions(sheet: int) -> (int, int, int, int)

   Returns ``(min_row, max_row, min_column, max_column)`` of the non-empty
   cells; ``(1, 1, 1, 1)`` for an empty sheet.

.. method:: Model.get_sheet_markup(sheet: int) -> str

   Returns a markdown-like table of the sheet (formulas, not values), useful
   for debugging and tests.

.. method:: Model.cycle_reference(value: str, start: int, end: int) -> (str, int, int)

   Cycles the references touched by the cursor through the four
   absolute/relative states, Excel F4 style (see :meth:`UserModel.cycle_reference`).

Styles
^^^^^^

Styles are dictionaries; see :doc:`objects`.

.. method:: Model.get_cell_style(sheet: int, row: int, column: int) -> dict
.. method:: Model.set_cell_style(sheet: int, row: int, column: int, style: dict)
.. method:: Model.get_column_style(sheet: int, column: int) -> dict | None
.. method:: Model.set_column_style(sheet: int, column: int, style: dict)
.. method:: Model.delete_column_style(sheet: int, column: int)
.. method:: Model.get_row_style(sheet: int, row: int) -> dict | None
.. method:: Model.set_row_style(sheet: int, row: int, style: dict)
.. method:: Model.delete_row_style(sheet: int, row: int)

Rows and columns
^^^^^^^^^^^^^^^^

.. method:: Model.insert_rows(sheet: int, row: int, row_count: int)
.. method:: Model.insert_columns(sheet: int, column: int, column_count: int)
.. method:: Model.delete_rows(sheet: int, row: int, row_count: int)
.. method:: Model.delete_columns(sheet: int, column: int, column_count: int)
.. method:: Model.get_column_width(sheet: int, column: int) -> float
.. method:: Model.get_row_height(sheet: int, row: int) -> float
.. method:: Model.set_column_width(sheet: int, column: int, width: float)
.. method:: Model.set_row_height(sheet: int, row: int, height: float)
.. method:: Model.set_column_hidden(sheet: int, column: int, hidden: bool)
.. method:: Model.set_row_hidden(sheet: int, row: int, hidden: bool)
.. method:: Model.is_column_hidden(sheet: int, column: int) -> bool
.. method:: Model.is_row_hidden(sheet: int, row: int) -> bool
.. method:: Model.get_frozen_rows_count(sheet: int) -> int
.. method:: Model.get_frozen_columns_count(sheet: int) -> int
.. method:: Model.set_frozen_rows_count(sheet: int, row_count: int)
.. method:: Model.set_frozen_columns_count(sheet: int, column_count: int)

Sheets
^^^^^^

.. method:: Model.add_sheet(sheet_name: str)
.. method:: Model.new_sheet()

   Adds a sheet with an automatically generated name.

.. method:: Model.delete_sheet(sheet: int)
.. method:: Model.rename_sheet(sheet: int, new_name: str)
.. method:: Model.set_sheet_color(sheet: int, color)

   ``color`` is ``None``, ``"#RRGGBB"`` or ``[theme_index, tint]``.

.. method:: Model.set_sheet_state(sheet: int, state: str)

   ``state`` is ``"visible"``, ``"hidden"`` or ``"veryHidden"``.

.. method:: Model.get_worksheets_properties() -> list[dict]
.. method:: Model.set_show_grid_lines(sheet: int, show_grid_lines: bool)

Merged cells
^^^^^^^^^^^^

.. method:: Model.merge_cells(sheet, start_row, start_column, end_row, end_column)

   Merges the range into a single cell anchored at its top-left corner. At
   most one cell of the range may have content: it moves to the anchor. Fails
   if the range is a single cell, intersects an existing merged cell or an
   array formula, or has more than one cell with content.

.. method:: Model.merge_cells_center(sheet, start_row, start_column, end_row, end_column)

   Same as ``merge_cells`` but also centers the content horizontally
   ("merge & center").

.. method:: Model.merge_cells_across(sheet, start_row, start_column, end_row, end_column)

   Merges each row of the range separately ("merge across"). All-or-nothing.

.. method:: Model.merge_cells_down(sheet, start_row, start_column, end_row, end_column)

   Merges each column of the range separately ("merge down"). All-or-nothing.

.. method:: Model.unmerge_cells(sheet, start_row, start_column, end_row, end_column)

   Removes every merged cell that intersects the range, keeping the content
   of the anchors. Unmerging nothing is not an error.

.. method:: Model.get_merged_cells(sheet: int) -> list[dict]

   One entry per merged cell: ``{"row", "column", "width", "height"}`` where
   ``(row, column)`` is the anchor cell.

Defined names
^^^^^^^^^^^^^

.. method:: Model.get_defined_name_list() -> list[dict]
.. method:: Model.new_defined_name(name: str, scope: int | None, formula: str, hidden: bool = False, comment: str = "")
.. method:: Model.update_defined_name(name, scope, new_name, new_scope, new_formula, new_hidden, new_comment)
.. method:: Model.delete_defined_name(name: str, scope: int | None)

Workbook properties
^^^^^^^^^^^^^^^^^^^

.. method:: Model.get_theme() -> dict
.. method:: Model.set_theme(theme: dict)
.. method:: Model.get_timezone() -> str
.. method:: Model.set_timezone(timezone: str)
.. method:: Model.get_locale() -> str
.. method:: Model.set_locale(locale: str)
.. method:: Model.get_language() -> str
.. method:: Model.set_language(language: str)
.. method:: Model.get_fmt_settings() -> dict
.. method:: Model.get_focus_on_open() -> tuple[int, int, int] | None
.. method:: Model.set_focus_on_open(focus: tuple[int, int, int] | None)

   The cell the workbook opens on, as ``(sheet, row, column)``, where ``sheet``
   is the sheet index. It is saved to xlsx as the active sheet and selected cell.
   With ``None`` the workbook opens on A1 of the first visible sheet.

.. method:: Model.get_iterative_calculation() -> dict
.. method:: Model.set_iterative_calculation(enabled: bool, maximum_iterations: int, maximum_change: float)

   Excel's iterative calculation, as ``{"enabled", "maximum_iterations",
   "maximum_change"}``. Off by default, with 100 iterations and a maximum change
   of 0.001. When enabled, circular references are recalculated, carrying on from
   the values the cells hold, until no cell changes by ``maximum_change`` or more,
   or for at most ``maximum_iterations`` times (1 to 32767). When disabled they
   evaluate to ``#CIRC!``. Setting it evaluates the workbook; invalid settings
   raise :class:`WorkbookError`. The settings are saved to xlsx.
