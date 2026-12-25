Attribute VB_Name = "TransposeProbe"
Option Explicit
Public Sub TransposeNativeProbe()
    Dim x As Variant
    Dim matrix(0 To 1, 3 To 4) As Variant
    Range("A1:B3").ClearContents
    Range("A1").Value2 = 7: Range("A3").Value2 = 9
    Range("B1").Value2 = 8: Range("B3").Value2 = 10
    On Error Resume Next
    Err.Clear
    x = Application.WorksheetFunction.Transpose(Array(1, 2, 3))
    Range("M1").Value2 = "vec|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
    Err.Clear
    x = WorksheetFunction.Transpose(Range("A1:A3"))
    Range("M2").Value2 = "column|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
    Err.Clear
    x = Application.Transpose(Range("A1:B1"))
    Range("M3").Value2 = "row|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
    Err.Clear
    x = WorksheetFunction.Transpose(7)
    Range("M4").Value2 = "scalar|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
    Err.Clear
    x = Application.Transpose(Range("A1"))
    Range("M5").Value2 = "single|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
    matrix(0, 3) = 1: matrix(1, 3) = CVErr(2042): matrix(0, 4) = DateSerial(2024, 1, 1)
    matrix(1, 4) = Empty
    Err.Clear
    x = WorksheetFunction.Transpose(matrix)
    Range("M6").Value2 = "matrix|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
    Err.Clear
    x = Application.Transpose(Range("A1,A3"))
    Range("M7").Value2 = "union|" & Err.Number & "|" & ShapeOf(x) & "|" & ElementTypes(x)
End Sub
Private Function ShapeOf(ByVal a As Variant) As String
    If Not IsArray(a) Then
        ShapeOf = TypeName(a)
        Exit Function
    End If
    On Error Resume Next
    ShapeOf = LBound(a, 1) & ":" & UBound(a, 1)
    ShapeOf = ShapeOf & "/" & LBound(a, 2) & ":" & UBound(a, 2)
End Function
Private Function ElementTypes(ByVal a As Variant) As String
    Dim n As Variant
    If Not IsArray(a) Then
        ElementTypes = CStr(VarType(a))
        Exit Function
    End If
    For Each n In a
        ElementTypes = ElementTypes & ":" & VarType(n)
        If Not IsError(n) Then
            If VarType(n) = vbString And IsDate(n) Then
                ElementTypes = ElementTypes & "=" & Format$(CDate(n), "yyyy-mm-dd")
            Else
                ElementTypes = ElementTypes & "=" & n
            End If
        End If
    Next n
End Function
