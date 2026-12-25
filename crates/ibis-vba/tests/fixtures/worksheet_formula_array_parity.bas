Attribute VB_Name = "FormulaArrayParityProbe"
Option Explicit

Public Sub ProbeFormulaArray()
    Range("D1").Value2 = 5
    Range("E1:F2").FormulaArray = "=D1+ROW(E1:F2)*10+COLUMN(E1:F2)"
    Range("H1").Formula = "=F2+1"
    Range("A1").Value2 = "Initial corners"
    Range("B1").Value2 = Range("E1").Value2 & "," & Range("F2").Value2
    Range("D1").Value2 = 10
    Range("A2").Value2 = "Updated follower and dependent"
    Range("B2").Value2 = Range("F2").Value2 & "," & Range("H1").Value2
    Range("A3").Value2 = "CurrentArray"
    Range("B3").Value2 = Range("F2").CurrentArray.Address
    Range("E4:F5").FormulaArray = "=3"
    Range("A4").Value2 = "Broadcast scalar"
    Range("B4").Value2 = Range("F5").Value2
    Range("E6:H6").FormulaArray = "={1,2,3}"
    Range("A5").Value2 = "Beyond source width"
    Range("B5").Value2 = IsError(Range("H6").Value2)
    Range("A6").Value2 = "Partial clear error"
    On Error Resume Next
    Range("F2").ClearContents
    Range("B6").Value2 = Err.Number
    On Error GoTo 0
    Range("E1:F2").ClearContents
    Range("A7").Value2 = "HasArray after whole clear"
    Range("B7").Value2 = Range("F2").HasArray
End Sub

Public Sub ProbeFormulaArrayAssignments()
    On Error Resume Next
    Range("D1:E2").FormulaArray = Array(1, 2)
    Range("A1").Value2 = Err.Number
    Range("B1").Value2 = Range("D1").HasArray
    Range("C1").Value2 = Range("D1").Value2
    Err.Clear
    Range("D4:E5").FormulaArray = 42
    Range("A2").Value2 = Err.Number
    Range("B2").Value2 = Range("D4").HasArray
    Range("C2").Value2 = Range("E5").Value2
    Err.Clear
    Range("D8:E9").FormulaArray = "plain text"
    Range("A3").Value2 = Err.Number
    Range("B3").Value2 = Range("D8").HasArray
    Range("C3").Value2 = Range("E9").Value2
    Err.Clear
    Range("D12").FormulaArray = True
    Range("A4").Value2 = Err.Number
    Range("B4").Value2 = Range("D12").HasArray
    Range("C4").Value2 = Range("D12").Value2
    Err.Clear
    Range("D14:E15").FormulaArray = "=7"
    Range("D14:E15").Value2 = 8
    Range("A5").Value2 = Err.Number
    Range("B5").Value2 = Range("D14").HasArray
    Range("C5").Value2 = Range("E15").Value2
    Err.Clear
    Range("D17:E18").FormulaArray = "=9"
    Range("D17:E18").Formula = "=10"
    Range("A6").Value2 = Err.Number
    Range("B6").Value2 = Range("D17").HasArray
    Range("C6").Value2 = Range("E18").Value2
    Err.Clear
    Range("D20:E21").FormulaArray = "=11"
    Range("D:E").ClearContents
    Range("A7").Value2 = Err.Number
    Range("B7").Value2 = Range("E21").HasArray
    Range("C7").Value2 = IsEmpty(Range("E21").Value2)
    Err.Clear
    Dim quote As String
    quote = Chr$(34)
    Range("D23:E24").FormulaArray = "=" & quote & String$(252, "x") & quote
    Range("A8").Value2 = Err.Number
    Range("B8").Value2 = Range("E24").HasArray
    Range("C8").Value2 = Len(Range("E24").FormulaArray)
    Err.Clear
    Range("D23:E24").FormulaArray = "=" & quote & String$(253, "x") & quote
    Range("A9").Value2 = Err.Number
    Range("B9").Value2 = Range("E24").HasArray
    Range("C9").Value2 = Len(Range("E24").FormulaArray)
    On Error GoTo 0
End Sub
