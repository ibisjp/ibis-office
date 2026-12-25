Attribute VB_Name = "LanguageParityProbe"
Option Explicit
Option Compare Text

Private Const BaseValue As Long = 20

Private Enum ProbeMode
    ModeOne = 1
    ModeThree = 3
End Enum

Public Sub LanguageParity()
    Dim values() As Long, fixed As String * 4, issue As Variant
    values = TypedValues(ModeThree)
    Debug.Print "array", VarType(values), LBound(values), UBound(values), values(-1), values(0)
    Debug.Print "paramarray", CountArguments(), CountArguments(1, "x", False)
    fixed = "AB"
    Mid$(fixed, 2, 1) = "Z"
    Debug.Print "fixed", "[" & fixed & "]", Len(fixed), NextCounter(), NextCounter()
    issue = CVErr(2042)
    Debug.Print "variant-error", VarType(issue), IsError(issue), CLng(issue)
    Debug.Print "logic", True Eqv False, Left$("Excel", 3), "A" Like "[a-z]", InStr(1, "AbC", "BC")
    Debug.Print "time", VarType(TimeSerial(36, 0, 0)), CDbl(TimeSerial(36, 0, 0))
    Debug.Print "unicode", AscW(Left$(ChrW(&HD83D&) & ChrW(&HDE00&), 1))
    Debug.Print "reverse", StrReverse("abc"), Len(StrReverse("")), AscW(StrReverse("A" & ChrW(&HD800&)))
    Debug.Print "byte-search", InStrB(1, "abc", "c", vbBinaryCompare), InStrB(1, "abC", "c", vbTextCompare)
    Debug.Print "search-lcid", InStr(1, "aI", ChrW(&H131), &H41F), InStr(1, "aI", ChrW(&H131), &H409)
    Debug.Print "random", CLng(Rnd(-1) * 16777216#)
    Randomize 42
    Debug.Print "random-reseed", CLng(Rnd * 16777216#), CLng(Rnd(0) * 16777216#)
    On 2 GoSub branchOne, branchTwo
    Debug.Print "iif", IIf(False, "first", "second")
    On 1 GoTo finished, branchOne
    Exit Sub
branchOne:
    Debug.Print "unexpected branch"
    Return
branchTwo:
    Debug.Print "gosub", 2
    Return
finished:
    Debug.Print "goto", 1
    NestedBranchParity
    FixedPointParity
    VariantSelectParity
End Sub

Private Sub VariantSelectParity()
    Dim number As Variant, numericText As Variant, low As Variant, high As Variant
    number = 4
    numericText = "4"
    low = "1"
    high = "9"
    Select Case number
        Case numericText
            Debug.Print "variant numeric and string matched"
        Case Is < numericText
            Debug.Print "variant-select", "number before text"
    End Select
    Select Case number
        Case low To high
            Debug.Print "variant number fell inside text range"
        Case "1" To "9"
            Debug.Print "variant-select-range", "typed bounds match"
    End Select
End Sub

Private Sub NestedBranchParity()
    Dim n As Long
    For n = 1 To 2
        If n = 1 Then GoTo outside
inside:
        Debug.Print "for-resume", n
    Next
    Exit Sub
outside:
    On 1 GoSub logBranch
    GoTo inside
    If False Then
logBranch:
        Debug.Print "nested-gosub"
        Return
    End If
End Sub

Private Sub FixedPointParity()
    Dim dateBeforeEpoch As Date
    dateBeforeEpoch = CDate(-1.75)
    Debug.Print "negative-date", CDbl(dateBeforeEpoch), Hour(dateBeforeEpoch)
    Debug.Print "negative-date-add", CDbl(DateAdd("h", 6, dateBeforeEpoch))
    Debug.Print "negative-date-operators", CDbl(dateBeforeEpoch + 0.25), dateBeforeEpoch - CDate(-1.25), VarType(dateBeforeEpoch - CDate(-1.25)), dateBeforeEpoch > -1.25, CDate(-0.25) = CDate(0.25)
    Debug.Print "fixed-mixed-type", VarType(CCur(2) + CDec(3))
    Debug.Print "fixed-mixed-value", CCur(2) + CDec(3)
End Sub

Private Function TypedValues(ByVal offset As Long) As Long()
    Dim items() As Long
    ReDim items(-1 To 0)
    items(-1) = BaseValue
    items(0) = BaseValue + offset
    TypedValues = items
End Function

Private Function CountArguments(ParamArray values() As Variant) As Long
    CountArguments = UBound(values) - LBound(values) + 1
End Function

Private Function NextCounter() As Long
    Static count As Long
    count = count + 1
    NextCounter = count
End Function
