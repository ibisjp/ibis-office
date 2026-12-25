Attribute VB_Name = "BorderParityProbe"
Option Explicit

Public Sub WorksheetBordersParity()
    Dim edges As Excel.Borders
    Dim topEdge As Excel.Border
    Dim topWeight As Excel.XlBorderWeight
    Set edges = Range("B2:D4").Borders
    Set topEdge = edges.Item(Index:=xlEdgeTop)
    topEdge.LineStyle = xlDash
    topWeight = xlMedium
    topEdge.Weight = topWeight
    topEdge.Color = RGB(1, 2, 3)
    Debug.Print topEdge.LineStyle, topEdge.Weight, topEdge.Color, topEdge.Parent.Address
    edges(xlInsideHorizontal).LineStyle = xlDashDot
    edges(xlInsideVertical).LineStyle = xlDot
    Range("C3").Borders(Index:=xlDiagonalUp).LineStyle = xlDouble
    Range("B2").Borders(xlEdgeTop).LineStyle = xlLineStyleNone
    Debug.Print IsNull(topEdge.LineStyle), edges.Color, edges.Count
    Debug.Print edges(xlEdgeBottom).LineStyle, edges(xlInsideVertical).LineStyle
    Debug.Print Range("C3").Borders(xlEdgeLeft).LineStyle
    Range("C3").Borders(xlEdgeLeft).LineStyle = xlLineStyleNone
    Debug.Print Range("B3").Borders(xlEdgeRight).LineStyle
    On Error Resume Next
    edges(99).LineStyle = xlContinuous
    Debug.Print Err.Number
    Err.Clear
    Range("A1,C1").Borders(xlEdgeLeft).Weight = xlThick
    Debug.Print Err.Number, Range("A1").Borders(xlEdgeLeft).Weight, Range("C1").Borders(xlEdgeLeft).Weight
End Sub
