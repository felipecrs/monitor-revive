# Imports a banked 8051 firmware into Ghidra, analyzes it and writes the C of every function.
# The output is vendor code: keep it in the device's vendor/ folder.
param([Parameter(Mandatory)][string]$Firmware, [string]$Out = (Join-Path (Split-Path $Firmware) 'ghidra'))
$ErrorActionPreference = 'Stop'
$fw = (Resolve-Path -LiteralPath $Firmware).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$tool = 'github:NationalSecurityAgency/ghidra@Ghidra_12.2_build'
mise install $tool
$ghidra = mise where $tool
$headless = Join-Path $ghidra 'support' ($IsWindows ? 'analyzeHeadless.bat' : 'analyzeHeadless')
$image = Join-Path $Out 'firmware.img' # a name without the [..] the loader would have to quote
Copy-Item -LiteralPath $fw $image
mise x java@temurin-21 -- $headless $Out monitor -import $image -overwrite `
    -loader BinaryLoader -loader-baseAddr 0x0 -loader-length 0x10000 -processor 8051:BE:16:default `
    -scriptPath $PSScriptRoot -preScript Banked8051.java $image -preScript KeilSwitch.java pre `
    -postScript KeilSwitch.java post -postScript DumpDecomp.java (Join-Path $Out 'decompiled.c') ALL
