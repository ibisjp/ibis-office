Private ClosingAttempt As Integer
Private Sub Workbook_Open()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = "Only choice"
    ThisWorkbook.Worksheets(1).Range("B3").Value2 = "drag source"
    With ThisWorkbook.Worksheets(1)
        .Range("I2:I3").Validation.Add Type:=xlValidateWholeNumber, Formula1:="1", Formula2:="100"
        .Range("I5").Validation.Add Type:=xlValidateDecimal, Formula1:="2", Formula2:="10"
    End With
End Sub
Private Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    If Target.Address = "$A$2" Then
        Sh.Range("C1").Value2 = Target.Value2
    End If
End Sub
Private Sub Workbook_BeforeClose(Cancel As Boolean)
    ClosingAttempt = ClosingAttempt + 1
    If ClosingAttempt = 1 Then
        ThisWorkbook.Worksheets(1).Range("A1").Value2 = "before/cancel"
        Cancel = True
    End If
End Sub
Private Sub Workbook_Deactivate()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = ThisWorkbook.Worksheets(1).Range("A1").Value2 & "/deactivate"
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = ClosingAttempt
End Sub
Private Sub Workbook_SheetSelectionChange(ByVal Sh As Object, ByVal Target As Range)
    If Target.Areas.Count > 1 Or Target.Address = "$I$2:$I$3" Then
        Sh.Range("F1").Value2 = Target.Address
    End If
    If Target.Address = "$B$6" Then
        Sh.Range("D1").Value2 = Sh.Range("D1").Value2 + 1
    End If
End Sub
