Attribute VB_Name = "ValidationProbe"
Option Explicit

Public Sub WorksheetValidationParity()
    Dim wholeRule As Excel.Validation
    Dim wholeNumber As Excel.XlDVType
    Set wholeRule = Range("A1:A3").Validation
    wholeNumber = xlValidateWholeNumber
    wholeRule.Add Formula2:=10, Type:=wholeNumber, AlertStyle:=xlValidAlertWarning, Formula1:=5
    Range("A1") = 6
    Range("A2") = 12
    Debug.Print wholeRule.Type, wholeRule.AlertStyle, wholeRule.Operator, wholeRule.Formula1, wholeRule.Formula2
    Debug.Print wholeRule.Value, Range("A2").Validation.Value, Range("A3").Validation.Value
    Range("A3").Validation.IgnoreBlank = False
    Debug.Print Range("A3").Validation.Value
    Range("A2").Validation.Delete
    Debug.Print Range("A2").Validation.Value, Range("A1").Validation.Value

    Range("B1:B2").Validation.Add Type:=xlValidateList, Formula1:="Blue,Red"
    Range("B1") = "red"
    Range("B2") = "green"
    Range("B2").Validation.InCellDropdown = False
    Debug.Print Range("B1").Validation.Formula1, Range("B1").Validation.Value, Range("B2").Validation.Value
    Debug.Print Range("B1").Validation.InCellDropdown, Range("B2").Validation.InCellDropdown

    Range("C1:C2").Validation.Add Type:=xlValidateCustom, Formula1:="=C1>D1"
    Range("C1") = 10
    Range("D1") = 8
    Range("C2") = 2
    Range("D2") = 4
    Debug.Print Range("C2").Validation.Formula1, Range("C1").Validation.Value, Range("C2").Validation.Value
    Range("C2").Validation.Modify Formula1:="=C2<D2"
    Range("B2").Validation.Modify Formula1:="Green,Yellow"
    Debug.Print Range("C2").Validation.Value, Range("B2").Validation.Value, Range("B2").Validation.InCellDropdown
    Range("A3").Validation.Modify Formula2:=7
    Debug.Print Range("A3").Validation.IgnoreBlank, Range("A3").Validation.AlertStyle, Range("A3").Validation.Formula1
    On Error Resume Next
    Range("A1").Validation.Add Type:=xlValidateList, Formula1:="Blue"
    Debug.Print Err.Number
    Err.Clear
    Range("F1").Validation.Add Type:=xlValidateCustom, Formula1:="=Table1[Column]"
    Debug.Print Err.Number
    Err.Clear
    Range("F1").Validation.Add Type:=xlValidateList, Formula1:=String(256, "x")
    Debug.Print Err.Number
    Range("F1").Validation.Add Type:=xlValidateList, Formula1:=String(255, "x")
    Debug.Print Len(Range("F1").Validation.Formula1)
End Sub
