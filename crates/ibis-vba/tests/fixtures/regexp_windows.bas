' SPDX-License-Identifier: AGPL-3.0-only
Public Sub ProbeRegExp()
    Dim re As Object, matches As Object, first As Object, parts As Object
    Dim m As Object, trace As String
    Set re = CreateObject("VBScript.RegExp")
    re.Pattern = "([a-z]+)([0-9]+)"
    re.Global = True
    re.IgnoreCase = True
    re.MultiLine = True
    Range("A1").Value2 = TypeName(re) & "/" & re.Pattern
    Range("A2").Value2 = CStr(re.Global) & "/" & CStr(re.IgnoreCase) & "/" & CStr(re.MultiLine)
    Range("A3").Value2 = CStr(re.Test("xyz")) & "/" & CStr(re.Test("A2"))
    Range("A4").Value2 = re.Replace("Ab12 cd3", "$2-$1")
    Set matches = re.Execute("Ab12 cd3")
    Set first = matches(0)
    Set parts = first.SubMatches
    Range("A5").Value2 = TypeName(matches) & "/" & matches.Count
    Range("A6").Value2 = TypeName(first) & "/" & first.Value & "/" & first.FirstIndex & "/" & first.Length
    Range("A7").Value2 = TypeName(parts) & "/" & parts.Count & "/" & parts.Item(0) & "/" & parts(1)
    For Each m In matches
        trace = trace & "/" & m.Value
    Next
    Range("A8").Value2 = trace
End Sub
