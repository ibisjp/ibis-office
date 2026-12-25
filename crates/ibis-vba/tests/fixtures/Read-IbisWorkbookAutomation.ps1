# SPDX-License-Identifier: AGPL-3.0-only
# Verify the read-only endpoint or running class printed by ibis-office-com serve.

#Requires -Version 5.1
[CmdletBinding(DefaultParameterSetName = 'Moniker')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Moniker')]
    [string]$Endpoint,

    [Parameter(Mandatory, ParameterSetName = 'ClassId')]
    [guid]$ClassId,

    [ValidateRange(1, 2147483647)]
    [int]$Sheet = 1,

    [ValidateRange(1, 1048576)]
    [int]$Row = 1,

    [ValidateRange(1, 16384)]
    [int]$Column = 1,

    [Parameter(Mandatory)]
    [double]$ExpectedNumber
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($env:OS -ne 'Windows_NT') {
    throw 'This probe requires Windows COM Automation.'
}
$book = if ($PSCmdlet.ParameterSetName -eq 'ClassId') {
    if ($ClassId -ne [guid]'4C967491-AC81-4D72-A59C-E5B85D9E1319') {
        throw 'Use the ibisOffice Workbook class ID printed by the running server.'
    }
    [Activator]::CreateInstance([type]::GetTypeFromCLSID($ClassId))
}
else {
    if ([System.IO.Path]::GetExtension($Endpoint) -ine '.ibiscom' -or
        -not [System.IO.Path]::IsPathRooted($Endpoint) -or
        (Test-Path -LiteralPath $Endpoint)) {
        throw 'Use the absolute, virtual .ibiscom endpoint printed by the running server.'
    }
    [System.Runtime.InteropServices.Marshal]::BindToMoniker($Endpoint)
}

try {
    # The endpoint exposes IDispatch without a discoverable type library.
    $actual = $book.GetType().InvokeMember(
        'ReadCell',
        [System.Reflection.BindingFlags]::InvokeMethod,
        $null,
        $book,
        [object[]]@($Sheet, $Row, $Column)
    )
    if ($actual -isnot [double] -or $actual -ne $ExpectedNumber) {
        $type = if ($null -eq $actual) { 'Null' } else { $actual.GetType().Name }
        throw "ReadCell($Sheet, $Row, $Column) returned $type '$actual'. Expected Double '$ExpectedNumber'."
    }
    [pscustomobject]@{
        Sheet = $Sheet
        Row = $Row
        Column = $Column
        Value = $actual
        Type = 'Double'
    }
}
finally {
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($book)
}
