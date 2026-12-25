Option Explicit
Private probing As Boolean
Private opens As Long
Private closes As Long
Private activates As Long

Public Sub Auto_Open()
    opens = opens + 1
    If probing Then Exit Sub
    ProbeRunAutoMacros
End Sub

Public Sub Auto_Close()
    closes = closes + 1
End Sub

Public Sub Auto_Activate()
    activates = activates + 1
End Sub

Public Sub ProbeRunAutoMacros()
    Dim previous As Long
    probing = True
    Range("A1").Value2 = "Explicit Auto_Open"
    previous = opens
    ThisWorkbook.RunAutoMacros Which:=xlAutoOpen
    Range("B1").Value2 = opens - previous
    Range("A2").Value2 = "Explicit Auto_Close"
    previous = closes
    ThisWorkbook.RunAutoMacros xlAutoClose
    Range("B2").Value2 = closes - previous
    Range("A3").Value2 = "Explicit Auto_Activate"
    previous = activates
    ActiveWorkbook.RunAutoMacros xlAutoActivate
    Range("B3").Value2 = activates - previous
    Range("A4").Value2 = "Document Auto_Deactivate"
    ThisWorkbook.RunAutoMacros xlAutoDeactivate
    Range("B4").Value2 = Val(Range("D1").Value2)
    Range("C4").Value2 = Val(Range("D2").Value2)
    Range("A5").Value2 = "Invalid selector error"
    On Error Resume Next
    ThisWorkbook.RunAutoMacros 99
    Range("B5").Value2 = Err.Number
    On Error GoTo 0
    probing = False
End Sub


Public Sub ProbeAutoMacroDiscovery()
    Dim beforeClose As Long, beforeActivate As Long
    beforeClose = closes
    beforeActivate = activates
    Auto_Close
    Auto_Activate
    Range("H1").Value2 = closes - beforeClose
    Range("H2").Value2 = activates - beforeActivate

    beforeClose = closes
    beforeActivate = activates
    ThisWorkbook.RunAutoMacros xlAutoClose
    ThisWorkbook.RunAutoMacros xlAutoActivate
    Range("H3").Value2 = closes - beforeClose
    Range("H4").Value2 = activates - beforeActivate
End Sub
