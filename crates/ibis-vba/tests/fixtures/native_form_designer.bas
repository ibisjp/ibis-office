Attribute VB_Name = "NativeFormDesigner"
Option Explicit

' Run in a disposable Excel workbook. Record a denied VBProject request without
' changing Excel security settings or touching other open workbooks.
Public Sub BuildNativeDesignerFixture()
    Dim book As Workbook, form As Object, layout As Object, frame As Object
    Dim page As Object, control As Object, destination As String, basic As String
    Dim index As Long, months As Variant
    destination = ThisWorkbook.Path & Application.PathSeparator & "ExcelDesignerFixture.xlsm"
    basic = ThisWorkbook.Path & Application.PathSeparator & "ExcelBasicForm.xlsm"
    If Len(Dir$(destination)) <> 0 Or Len(Dir$(basic)) <> 0 Then Exit Sub
    On Error GoTo Failed
    Set book = Workbooks.Add(xlWBATWorksheet)
    Set form = book.VBProject.VBComponents.Add(3)
    form.Properties("Width") = 300
    form.Properties("Height") = 200
    Set layout = form.Designer
    form.Properties("Width") = form.Properties("Width") + 300 - layout.InsideWidth
    form.Properties("Height") = form.Properties("Height") + 200 - layout.InsideHeight
    For index = 1 To book.VBProject.References.Count
        With book.VBProject.References(index)
            ThisWorkbook.Worksheets(1).Cells(index, 2).Value2 = .Name
            ThisWorkbook.Worksheets(1).Cells(index, 3).Value2 = .GUID
            ThisWorkbook.Worksheets(1).Cells(index, 4).Value2 = .Major & "." & .Minor
        End With
    Next
    Set control = layout.Controls.Add("Forms.Label.1", "Label1")
    control.Left = 12
    control.Top = 20
    Set control = layout.Controls.Add("Forms.TextBox.1", "TextBox1")
    Set control = layout.Controls.Add("Forms.CommandButton.1", "CommandButton1")
    book.Worksheets(1).Cells(1, 1).Value2 = 42
    book.VBProject.VBComponents.Add(1).CodeModule.AddFromString "Public Sub TestEntry()" & vbCrLf & "End Sub"
    book.SaveAs basic, xlOpenXMLWorkbookMacroEnabled
    months = Split("January February March April May June July August September October November December")
    For index = 0 To 11
        book.Worksheets(1).Cells(index + 1, 1).Value2 = months(index)
    Next
    Set control = layout.Controls.Add("Forms.ListBox.1", "ListBox1")
    control.RowSource = "A1:A12"
    Set control = layout.Controls.Add("RefEdit.Ctrl", "RefEdit1")
    control.Width = 150
    control.Height = 24
    Set control = layout.Controls.Add("Forms.CheckBox.1", "CheckBox1")
    Set control = layout.Controls.Add("Forms.Image.1", "Image1")
    Set control = layout.Controls.Add("Forms.TabStrip.1", "TabStrip1")
    Set page = layout.Controls.Add("Forms.MultiPage.1", "MultiPage1")
    Set form = book.VBProject.VBComponents.Add(3)
    For index = 1 To 3
        Set control = form.Designer.Controls.Add("Forms.Label.1", "Temp" & index)
    Next
    Set frame = form.Designer.Controls.Add("Forms.Frame.1", "Frame1")
    frame.Caption = "Order details"
    For index = 1 To 3
        form.Designer.Controls.Remove "Temp" & index
    Next
    Set control = frame.Controls.Add("Forms.CommandButton.1", "CommandButton1")
    book.SaveAs destination, xlOpenXMLWorkbookMacroEnabled
    book.Close False
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = "saved"
    Exit Sub
Failed:
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = CStr(Err.Number) & " " & Err.Description
    If Not book Is Nothing Then book.Close False
End Sub
