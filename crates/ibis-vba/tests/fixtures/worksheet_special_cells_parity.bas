Attribute VB_Name = "WorksheetSpecialCellsParityProbe"
Option Explicit

Public Sub WorksheetSpecialCellsParity()
    Dim sample As Range, hit As Range
    Set sample = Range("A1:D3")
    Range("A1:B2").Value2 = 7
    Range("C1").Value2 = "constant"
    Range("C2").Value2 = True
    Range("C3").Formula = "=1/0"
    Range("D1").Formula = "=2*3"
    Range("D3").Value2 = 99

    Set hit = sample.SpecialCells(Value:=xlNumbers, Type:=xlCellTypeConstants)
    Debug.Print "constants", hit.Address, hit.Areas.Count
    Debug.Print "text-logical", sample.SpecialCells(xlCellTypeConstants, xlTextValues + xlLogical).Address
    Debug.Print "formula-error", sample.SpecialCells(xlCellTypeFormulas, xlErrors).Address
    Debug.Print "blanks", sample.SpecialCells(xlCellTypeBlanks).Address
    Debug.Print "last", ActiveSheet.Cells.SpecialCells(xlCellTypeLastCell).Address
    Debug.Print "used", ActiveSheet.UsedRange.Address
    Debug.Print "relative", sample.Cells(2, 3).Address

    On Error Resume Next
    Set hit = sample.SpecialCells(xlCellTypeFormulas, xlLogical)
    Debug.Print "no match", Err.Number
End Sub

Public Sub ProbeSpecialCellExtent()
    Dim values(1 To 7) As Variant, i As Long
    Range("D4").Value2 = 7
    Range("E5").NumberFormat = "0.00"
    Range("F7:F8").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlBetween, 1, 9
    values(1) = ActiveSheet.UsedRange.Address
    values(2) = Range("D4").SpecialCells(xlCellTypeLastCell).Address
    values(3) = Range("D4").SpecialCells(xlCellTypeBlanks).Address
    On Error Resume Next
    values(4) = Range("D4").SpecialCells(xlCellTypeAllValidation).Address
    If Err.Number <> 0 Then values(4) = Err.Number
    Err.Clear
    values(5) = Range("F7").SpecialCells(xlCellTypeSameValidation).Address
    If Err.Number <> 0 Then values(5) = Err.Number
    Err.Clear
    values(6) = Range("F7:F7").SpecialCells(xlCellTypeVisible).Address
    If Err.Number <> 0 Then values(6) = Err.Number
    Err.Clear
    values(7) = Range("F8:G9").SpecialCells(xlCellTypeAllValidation).Address
    If Err.Number <> 0 Then values(7) = Err.Number
    On Error GoTo 0
    For i = 1 To 7
        Cells(20 + i, 1).Value2 = values(i)
    Next i
End Sub
