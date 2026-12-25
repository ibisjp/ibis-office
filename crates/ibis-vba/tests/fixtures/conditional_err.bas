Attribute VB_Name = "ConditionalAndErrProbe"
#Const ProbeFlag = 3
#If False Then
    #Const ExcludedFlag = 7
#End If
Public Sub ConditionalAndErrCheck()
#If ProbeFlag = 3 And VBA7 And Win64 Then
    Debug.Print "COND=WIN64"
#ElseIf VBA7 Then
    Debug.Print "COND=VBA7"
#Else
    Debug.Print "COND=NONE"
#End If
#If ExcludedFlag = 7 Then
    Debug.Print "EXCLUDED=SET"
#Else
    Debug.Print "EXCLUDED=UNSET"
#End If
    On Error Resume Next
    Err.Number = 42
    Err.Description = "details"
    Err.Source = "application"
    Err.HelpFile = "help.chm"
    Err.HelpContext = 17
    Debug.Print Err.Number & "|" & Err.Description & "|" & Err.Source & "|" & Err.HelpFile & "|" & Err.HelpContext
    Err.Raise 6
    Debug.Print Err.Number & "|" & Err.Description & "|" & Err.Source & "|" & Err.HelpFile & "|" & Err.HelpContext
    Error 6
    Debug.Print Err.Number & "|" & Err.Description
End Sub
