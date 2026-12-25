Attribute VB_Name = "WorkbookObjectModelParity"
Option Explicit

Public Sub ProbeWorkbookObjectModel()
    If Range("H1").Value2 = "Complete" Then Exit Sub

    Range("A1").IndentLevel = 3
    Range("B1").IndentLevel = 15
    Range("C1").IndentLevel = 8
    Range("A1,C1").InsertIndent InsertAmount:=-2
    Dim overflow As Long
    On Error Resume Next
    Range("A1:B1").InsertIndent 1
    overflow = Err.Number
    On Error GoTo 0
    Range("H2").Value2 = Range("A1").IndentLevel
    Range("H3").Value2 = Range("B1").IndentLevel
    Range("H4").Value2 = Range("C1").IndentLevel
    Range("H5").Value2 = overflow

    ThisWorkbook.Names.Add Name:="ParityGlobal", RefersTo:="=42"
    ThisWorkbook.Names.Add Name:="ParityHidden", RefersTo:="=17", Visible:=False
    Range("D3").ListNames
    Range("H6").Value2 = Range("D3").Value2
    Range("H7").Value2 = "ref:" & Range("E3").Formula
    Range("H8").Value2 = IsEmpty(Range("D4").Value2)

    Range("J2").Value2 = 2
    Range("J3").Value2 = 16
    Range("J4").Value2 = 64
    Dim frame As ChartObject, a As Axis
    Set frame = ActiveSheet.ChartObjects.Add(12, 160, 300, 200)
    frame.Chart.ChartType = xlColumnClustered
    frame.Chart.SetSourceData Source:=Range("J2:J4")
    Set a = frame.Chart.Axes(xlValue)
    a.ScaleType = Excel.XlScaleType.xlScaleLogarithmic
    a.LogBase = 2.5
    Range("H9").Value2 = a.ScaleType
    Range("H10").Value2 = a.LogBase

    Range("H1").Value2 = "Complete"
End Sub
