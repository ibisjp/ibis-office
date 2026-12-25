Attribute VB_Name = "HijriParityProbe"
Option Explicit

Public Sub HijriParity()
    Dim currentCalendar As Integer, firstDay As Date, shifted As Date
    currentCalendar = Calendar
    On Error GoTo RestoreCalendar
    Calendar = vbCalHijri
    firstDay = DateSerial(45, 1, 1)
    Debug.Print "hijri", Year(firstDay), Month(firstDay), Day(firstDay)
    Debug.Print "numeric-parse", CDate("1/1/1445") = firstDay
    Debug.Print "custom", Format$(firstDay, "yyyy-mm-dd")
    shifted = DateAdd("m", 1, DateSerial(1445, 1, 30))
    Debug.Print "month-end", Month(shifted), Day(shifted), DateDiff("m", firstDay, shifted)
    Calendar = vbCalGreg
    Debug.Print "gregorian", Year(firstDay), Month(firstDay), Day(firstDay), CDbl(firstDay)
RestoreCalendar:
    Calendar = currentCalendar
    If Err.Number <> 0 Then Debug.Print "calendar-error", Err.Number
End Sub
