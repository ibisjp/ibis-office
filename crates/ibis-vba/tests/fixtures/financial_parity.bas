Attribute VB_Name = "FinancialParityProbe"
Option Explicit

Public Sub FinancialParity()
    Dim payment As Double, flows(-2 To 0) As Double
    payment = Pmt(0.25, 2, 100)
    Debug.Print TypeName(payment), Round(payment, 8), Round(Pmt(0.25, 2, 100, 0, 1), 8)
    Debug.Print Abs(FV(0.25, 2, payment, 100)) < 0.0000001, _
                Round(PV(0.25, 2, payment), 8), Round(NPer(0.25, payment, 100), 8)
    Debug.Print FV(0, 10, -2, -5), PV(0, 10, -2, -5), Pmt(0, 10, 100), NPer(0, -10, 100)
    flows(-2) = -100
    flows(-1) = 50
    flows(0) = 100
    Debug.Print SLN(1000, 100, 5), SYD(1000, 100, 5, 1), SYD(1000, 100, 5, 5)
    Debug.Print Round(NPV(0.25, flows), 8), NPV(0, flows)
End Sub

Public Sub FinancialEdges()
    Dim output As Double, flows(1 To 2) As Double
    flows(1) = -100
    flows(2) = 125
    On Error Resume Next
    output = Pmt(0.25, 0, 100)
    Debug.Print "zero periods", Err.Number
    Err.Clear
    output = FV(0.25, 2, -5, 100, 2)
    Debug.Print "payment timing", Err.Number, output
    Err.Clear
    output = SYD(1000, 100, 5, 6)
    Debug.Print "depreciation period", Err.Number
    Err.Clear
    output = NPV(-1, flows)
    Debug.Print "negative full rate", Err.Number
End Sub
