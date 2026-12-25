Attribute VB_Name = "WorksheetTableHeadersProbe"
Option Explicit

' Run on a freshly created worksheet for each argument value.
Public Sub WorksheetTableHeadersParity(ByVal occupiedAbove As Boolean)
    Dim ws As Worksheet, table As ListObject
    Set ws = ActiveSheet
    If occupiedAbove Then
        ws.Range("B1").Value2 = "above"
    End If
    ws.Range("B2").Value2 = 5
    ws.Range("C2").Formula = "=B2+1"
    ws.Range("B3").Value2 = 7
    ws.Range("B4").Value2 = "below"
    ws.Range("D2").Value2 = "outside"
    Set table = ws.ListObjects.Add(xlSrcRange, ws.Range("B2:C3"), , xlNo)

    Debug.Print "ranges", table.Range.Address, table.HeaderRowRange.Address, table.DataBodyRange.Address
    Debug.Print "above", ws.Range("B1").Value2
    Debug.Print "source", ws.Range("B3").Value2, ws.Range("C3").Formula, ws.Range("B4").Value2
    Debug.Print "adjacent", ws.Range("B5").Value2, ws.Range("D2").Value2
End Sub
