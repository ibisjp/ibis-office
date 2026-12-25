Attribute VB_Name = "WorkbookChartApiParity"
Option Explicit

Public Sub ProbeWorkbookChartApi()
    If Range("H1").Value2 = "Complete" Then Exit Sub

    Range("A1").Value2 = 2
    Range("A2").Value2 = 16
    Range("A3").Value2 = 64
    Dim frame As ChartObject, plot As Chart, part As Object
    Set frame = ActiveSheet.ChartObjects.Add(12, 160, 300, 200)
    Set plot = frame.Chart
    plot.ChartType = xlColumnClustered
    plot.SetSourceData Source:=Range("A1:A3")
    plot.HasLegend = True
    plot.HasTitle = True
    plot.ChartTitle.Text = "Revenue"

    Set part = plot.Evaluate("Legend")
    Range("H2").Value2 = (part Is plot.Legend)
    Set part = plot.[Plot Area]
    Range("H3").Value2 = (part Is plot.PlotArea)
    Set part = plot.[Series 1]
    Range("H4").Value2 = (part Is plot.SeriesCollection(1))

    plot.Legend.Font.Name = "Arial"
    plot.Legend.Font.Size = 13
    plot.ChartTitle.Font.Bold = True
    Range("H5").Value2 = plot.[Legend].Font.Name
    Range("H6").Value2 = plot.Legend.Font.Size
    Range("H7").Value2 = plot.ChartTitle.Font.Bold

    plot.HasAxis(xlValue, xlPrimary) = False
    Range("H8").Value2 = plot.HasAxis(xlValue, xlPrimary)
    Range("H9").Value2 = plot.HasAxis(xlCategory, xlPrimary)
    plot.HasAxis(xlValue, xlPrimary) = True
    Range("H10").Value2 = plot.HasAxis(xlValue, xlPrimary)

    Application.StatusBar = "Parity check"
    Range("H11").Value2 = Application.StatusBar
    Application.StatusBar = False
    Range("H12").Value2 = Application.StatusBar

    plot.HasDataTable = True
    Range("H13").Value2 = plot.HasDataTable
    With plot.DataTable
        .HasBorderHorizontal = False
        .HasBorderVertical = False
        .HasBorderOutline = True
        .ShowLegendKey = True
        Range("H14").Value2 = .HasBorderHorizontal
        Range("H15").Value2 = .HasBorderVertical
        Range("H16").Value2 = .HasBorderOutline
        Range("H17").Value2 = .ShowLegendKey
        .Delete
    End With
    Range("H18").Value2 = plot.HasDataTable

    Range("B5").Value2 = "North"
    Range("C5").Value2 = "South"
    Range("A6").Value2 = "Jan"
    Range("A7").Value2 = "Feb"
    Range("A8").Value2 = "Mar"
    Range("B6:B8").Value2 = 10
    Range("C6:C8").Value2 = 15
    plot.SetSourceData Source:=Range("A5:C8"), PlotBy:=xlColumns
    Range("H19").Value2 = plot.PlotBy
    plot.PlotBy = xlRows
    Range("H20").Value2 = plot.PlotBy
    Range("H21").Value2 = plot.SeriesCollection.Count
    Range("H22").Value2 = plot.SeriesCollection(1).Name

    Set frame = ActiveSheet.ChartObjects.Add(12, 380, 300, 200)
    Set plot = frame.Chart
    plot.ChartType = xlLine
    plot.SetSourceData Source:=Range("A1:A3")
    With plot.SeriesCollection(1)
        .MarkerStyle = xlMarkerStyleStar
        .MarkerSize = 9
        Range("H23").Value2 = .MarkerStyle
        Range("H24").Value2 = .MarkerSize
        .MarkerStyle = xlMarkerStyleNone
        Range("H25").Value2 = .MarkerStyle
    End With
    Range("H26").Value2 = WorksheetFunction.TextJoin("|", True, Range("A6:A8"))
    Range("H27").Value2 = WorksheetFunction.Concat(Range("A6:A8"))
    Range("H1").Value2 = "Complete"
End Sub
