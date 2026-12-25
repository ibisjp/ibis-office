Option Explicit
Public Sub CaptureWorksheetDates()
    Dim mode As Long, index As Long, outputRow As Long, item As Range
    Dim serials As Variant
    serials = Array(-1.25, -0.5, 0, 0.5, 1, 59.5, 60, 60.5, 61)
    For mode = 0 To 1
        ThisWorkbook.Date1904 = (mode <> 0)
        Range("A1:A9").NumberFormat = "yyyy-mm-dd hh:mm:ss"
        For index = LBound(serials) To UBound(serials)
            Set item = Cells(index + 1, 1)
            item.Value2 = serials(index)
            outputRow = 1 + mode * 11 + index
            Cells(outputRow, 5).Value2 = VarType(item.Value)
            Cells(outputRow, 6).Value2 = CDbl(item.Value)
            Cells(outputRow, 7).Value2 = item.Value2
        Next
        Range("B1:B2").NumberFormat = "hh:mm:ss"
        Range("B1").Value2 = 0.5
        Cells(10 + mode * 11, 5).Value2 = VarType(Range("B1").Value)
        Cells(10 + mode * 11, 6).Value2 = CDbl(Range("B1").Value)
        Range("B2").Value2 = 1.5
        Cells(11 + mode * 11, 5).Value2 = VarType(Range("B2").Value)
        Cells(11 + mode * 11, 6).Value2 = CDbl(Range("B2").Value)
    Next
    ThisWorkbook.Date1904 = False
    Range("B3:B7").NumberFormat = "$0.0000"
    Range("B3").Value = CCur(1.225)
    Range("B4").Value = CCur(-1.225)
    Range("B5").Value = CCur(1.235)
    Range("B6").Value = CCur(-1.235)
    Range("B7").Value2 = CCur(1.23456)
    For index = 3 To 7
        Set item = Cells(index, 2)
        Cells(index + 20, 5).Value2 = VarType(item.Value)
        Cells(index + 20, 6).Value2 = CDbl(item.Value)
        Cells(index + 20, 7).Value2 = item.Value2
    Next
    Range("C1:C4").NumberFormat = "yyyy-mm-dd hh:mm:ss"
    Range("C1").Value = CDate(2.5)
    Range("C2").Value2 = CDate(2.5)
    On Error Resume Next
    Range("C3").Value = CDate(-1.25)
    Cells(30, 5).Value2 = Err.Number
    Err.Clear
    Range("C4").Value2 = CDate(-1.25)
    Cells(31, 5).Value2 = Err.Number
    On Error GoTo 0
    For index = 1 To 4
        Cells(27 + index, 7).Value2 = Cells(index, 3).Value2
    Next
End Sub
