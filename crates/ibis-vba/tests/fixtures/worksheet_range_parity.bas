Attribute VB_Name = "WorksheetRangeParityProbe"
Option Explicit

Public Sub WorksheetRangeParity()
    Dim sheet As Worksheet, sample As Range
    Set sheet = ThisWorkbook.Worksheets.Item(Index:=1)
    Set sample = sheet.Range(Cell2:="C3", Cell1:=sheet.Cells(2, 2))
    Debug.Print "endpoints", sample.Address, sheet.Range(Cell1:="D4").Address
    Debug.Print "item", sample.Item(RowIndex:=3).Address, sample.Item(ColumnIndex:="C", RowIndex:=2).Address
    Debug.Print "default", sample(4).Address
    Debug.Print "first-area", sheet.Range("B2:C3,K9").Item(5).Address
    Debug.Print "axis", sample.Rows.Item(3).Address, sample.Columns.Item("B").Address
    Debug.Print "r1c1", sample.Address(ReferenceStyle:=xlR1C1)
    Debug.Print "external", sample.Address(External:=True)
    Debug.Print "global-range", Range(Cell1:="A1").Address
    Debug.Print "intersect", Application.Intersect(Arg30:=sheet.Range("C3"), Arg2:=sample, Arg1:=sheet.Range("C2:C4")).Address

    On Error Resume Next
    Debug.Print sample.Rows.Item(1, 1).Address
    Debug.Print "axis-error", Err.Number
    Err.Clear
    Debug.Print sheet.Range("XFD1048576").Item(2).Address
    Debug.Print "boundary-error", Err.Number
    On Error GoTo 0
End Sub

' Use an empty, disposable worksheet.
Public Sub WorksheetRangeEndParity()
    Dim direction As Excel.XlDirection
    direction = Excel.xlUp
    Range("D2:D4").Value2 = 7
    Range("D6").Formula = "="""""
    Range("D8").NumberFormat = "0.00"
    Range("D1000000").Value2 = 9
    Range("B1:D1").Value2 = 5
    Debug.Print Cells(Rows.Count, 4).End(Direction:=direction).Row
    Debug.Print Range("D2").End(xlDown).Address, Range("D4").End(xlDown).Address
    Debug.Print Range("D7").End(xlDown).Address
    Debug.Print Range("B1").End(xlToRight).Column, Range("XFD1").End(xlToLeft).Column
    Debug.Print Range("J3,B2").Row, Range("J3,B2").Column
    Debug.Print Range("A20").End(xlToLeft).Address, Range("A20").End(xlToRight).Address
    Rows(5).Hidden = True
    Debug.Print Range("D2").End(xlDown).Address
    On Error Resume Next
    Debug.Print Range("A1").End(42).Address
    Debug.Print Err.Number
End Sub

' Use an empty, disposable worksheet.
Public Sub WorksheetRangeSortParity()
    Dim dataOption As Excel.XlSortDataOption
    dataOption = xlSortTextAsNumbers
    Range("A2:A3").NumberFormat = "@"
    Range("A2").Value2 = "10"
    Range("A3").Value2 = "2"
    Range("A4").Value2 = 3
    Range("A5").Value2 = "other"
    Range("B2").Value2 = "ten"
    Range("B3").Value2 = "two"
    Range("B4").Value2 = "three"
    Range("B5").Value2 = "other"
    Range("A2:B5").Sort Key1:=Range("A2"), DataOption1:=xlSortNormal, Header:=xlNo
    Debug.Print Range("B2").Value2, Range("B3").Value2, Range("B4").Value2, Range("B5").Value2
    Range("A2:B5").Sort Key1:=Range("A2"), DataOption1:=dataOption, Header:=xlNo
    Debug.Print Range("B2").Value2, Range("B3").Value2, Range("B4").Value2, Range("B5").Value2
    Debug.Print VarType(Range("A2").Value2), VarType(Range("A3").Value2), VarType(Range("A4").Value2)
    On Error Resume Next
    Range("A2:B5").Sort Key1:=Range("A2"), DataOption1:=42
    Debug.Print Err.Number
End Sub
