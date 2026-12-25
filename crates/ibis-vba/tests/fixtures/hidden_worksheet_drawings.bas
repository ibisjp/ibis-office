Attribute VB_Name = "HiddenWorksheetDrawingsProbe"
Option Explicit

' Import into a disposable macro-enabled workbook containing at least one other worksheet.
Public Sub SetUpHiddenWorksheetDrawings()
    Dim fixture As Worksheet
    Dim box As Shape
    Set fixture = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1))
    fixture.Name = "HiddenDrawingProbe"
    Set box = fixture.Shapes.AddShape(msoShapeRectangle, 12, 19, 38, 44)
    box.Name = "OriginalBox"
    box.AlternativeText = "Drawing before hide"
    fixture.Visible = xlSheetVeryHidden

    Debug.Print "After hide", fixture.Visible, fixture.Shapes.Count
    On Error Resume Next
    box.Left = 35
    box.Rotation = 20
    box.LockAspectRatio = msoTrue
    box.Width = 76
    Debug.Print "Update hidden shape", Err.Number
    Err.Clear
    Set box = fixture.Shapes.AddShape(msoShapeRectangle, 4, 5, 6, 7)
    Debug.Print "Add hidden shape", Err.Number
    If Err.Number = 0 Then
        box.Name = "AddedWhileHidden"
        box.Visible = msoFalse
    End If
    On Error GoTo 0
    InspectHiddenWorksheetDrawings
End Sub

' Run after saving, closing, and reopening the disposable workbook.
Public Sub InspectHiddenWorksheetDrawings()
    Dim fixture As Worksheet
    Dim box As Shape
    Set fixture = ThisWorkbook.Worksheets("HiddenDrawingProbe")
    Debug.Print "Visibility and shape count", fixture.Visible, fixture.Shapes.Count
    For Each box In fixture.Shapes
        Debug.Print box.Name, box.Left, box.Top, box.Width, box.Height, box.Rotation
        Debug.Print "AlternativeText", box.AlternativeText, "Aspect lock", box.LockAspectRatio, "Visible", box.Visible
    Next
End Sub

' Run after InspectHiddenWorksheetDrawings in the same disposable workbook.
Public Sub TraceHiddenWorksheetStructure()
    Dim fixture As Worksheet
    Dim duplicate As Worksheet
    Dim previousCount As Long
    Dim showAlerts As Boolean
    showAlerts = Application.DisplayAlerts
    On Error GoTo Failed
    Set fixture = ThisWorkbook.Worksheets("HiddenDrawingProbe")
    previousCount = ThisWorkbook.Worksheets.Count
    fixture.Copy Before:=ThisWorkbook.Worksheets(1)
    Set duplicate = ThisWorkbook.Worksheets(1)
    Debug.Print "Copy", duplicate.Visible, duplicate.Shapes.Count, ThisWorkbook.Worksheets.Count - previousCount
    duplicate.Shapes("OriginalBox").Left = 55
    Debug.Print "Shape left", fixture.Shapes("OriginalBox").Left, duplicate.Shapes("OriginalBox").Left
    duplicate.Move After:=ThisWorkbook.Worksheets(2)
    Debug.Print "Move", duplicate.Index, duplicate.Visible
    Application.DisplayAlerts = False
    duplicate.Delete
    Application.DisplayAlerts = showAlerts
    Debug.Print "Delete", ThisWorkbook.Worksheets.Count - previousCount, fixture.Visible
    Exit Sub
Failed:
    Application.DisplayAlerts = showAlerts
    Debug.Print "Error", Err.Number, Err.Description
End Sub

' Run on a fresh probe workbook. Save and reopen it before calling InspectHiddenWorksheetChartCopy.
Public Sub TraceHiddenWorksheetChartCopy()
    Dim fixture As Worksheet
    Dim duplicate As Worksheet
    Dim anchor As Worksheet
    Dim chart As ChartObject
    Dim values As Variant
    Set fixture = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1))
    fixture.Name = "ChartCopyProbe"
    fixture.Range("A1") = 7
    fixture.Range("A2") = 9
    Set chart = fixture.ChartObjects.Add(20, 24, 160, 80)
    fixture.Shapes(chart.Name).Name = "ProbeChart"
    chart.Chart.SetSourceData Source:=fixture.Range("A1:A2")
    fixture.Visible = xlSheetVeryHidden
    Set anchor = ThisWorkbook.Worksheets(1)
    fixture.Copy Before:=anchor
    Set duplicate = ThisWorkbook.Worksheets(anchor.Index - 1)
    duplicate.Range("A1") = 42
    values = chart.Chart.SeriesCollection(1).Values
    Debug.Print "Original chart", values(1), values(2)
    InspectHiddenWorksheetChartCopy
End Sub

Public Sub InspectHiddenWorksheetChartCopy()
    Dim duplicate As Worksheet
    Dim chart As ChartObject
    Dim points As Series
    Dim values As Variant
    Set duplicate = ThisWorkbook.Worksheets("ChartCopyProbe (2)")
    Set chart = duplicate.ChartObjects("ProbeChart")
    Set points = chart.Chart.SeriesCollection(1)
    values = points.Values
    Debug.Print "Copied chart", duplicate.Visible, chart.Name, values(1), values(2)
End Sub

' Run on a fresh macro-enabled workbook. Inspect again after saving and reopening.
Public Sub PlaceHiddenDrawingCorners()
    Dim fixture As Worksheet, plot As ChartObject, box As Shape
    Set fixture = ThisWorkbook.Worksheets(1)
    fixture.Name = "CornerProbeSheet"
    Set plot = fixture.ChartObjects.Add(20, 24, 100, 70)
    plot.Left = fixture.Range("B2").Left + 2
    plot.Top = fixture.Range("B2").Top + 2
    plot.Width = fixture.Range("B2").Width
    plot.Height = fixture.Range("B2").Height
    Set box = fixture.Shapes.AddShape(msoShapeRectangle, _
        fixture.Range("D4").Left + 3, fixture.Range("D4").Top + 3, _
        fixture.Range("D4").Width, fixture.Range("D4").Height)
    box.Name = "CornerBox"
    Worksheets.Add After:=fixture
    fixture.Visible = xlSheetVeryHidden
    InspectHiddenDrawingCorners
End Sub
Public Sub InspectHiddenDrawingCorners()
    Dim fixture As Worksheet, plot As ChartObject, box As Shape
    Set fixture = ThisWorkbook.Worksheets("CornerProbeSheet")
    Set plot = fixture.ChartObjects(1)
    Set box = fixture.Shapes("CornerBox")
    Debug.Print plot.TopLeftCell.Address, plot.BottomRightCell.Address
    Debug.Print box.TopLeftCell.Address, box.BottomRightCell.Address
    Debug.Print plot.TopLeftCell.Parent Is fixture, box.BottomRightCell.Parent Is fixture
End Sub
