Attribute VB_Name = "WorksheetDatesParityProbe"
Option Explicit

Public Sub WorksheetDatesParity()
    Dim serials As Variant, i As Long, item As Range
    serials = Array(-1.25, 0, 0.5, 1, 59.5, 60, 60.5, 61)
    Range("A1:A8").NumberFormat = "yyyy-mm-dd hh:mm"
    For i = LBound(serials) To UBound(serials)
        Set item = Cells(i + 1, 1)
        item.Value2 = serials(i)
        Debug.Print "serial", item.Value2, VarType(item.Value), CDbl(item.Value)
    Next i

    Range("B1").NumberFormat = "hh:mm"
    Range("B1").Value2 = 0.5
    Debug.Print "time", VarType(Range("B1").Value), CDbl(Range("B1").Value)
    Range("B2:B3").NumberFormat = "$0.00"
    Range("B2").Value = CCur(1.23456)
    Range("B3").Value2 = 1.23456
    Debug.Print "currency", VarType(Range("B2").Value), Range("B2").Value2
    Debug.Print "raw-currency", VarType(Range("B3").Value), Range("B3").Value2

    Range("C1:C2").NumberFormat = "yyyy-mm-dd hh:mm"
    Range("C1").Value = CDate(2.5)
    On Error Resume Next
    Range("C2").Value = CDate(-1.25)
    Debug.Print "date-write", Range("C1").Value2, Range("C2").Value2, Err.Number
    On Error GoTo 0
End Sub
