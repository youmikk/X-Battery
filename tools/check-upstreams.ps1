# Read-only comparison with the revisions in upstreams.json.
[CmdletBinding()]
param([string]$Repository)

$ErrorActionPreference = 'Stop'
$options = @()
if ($Repository) { $options += $Repository }
& node (Join-Path $PSScriptRoot 'upstream-review.mjs') @options
if ($LASTEXITCODE -ne 0) { throw 'Incomplete upstream review. See the report above.' }
