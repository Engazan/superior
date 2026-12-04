$ErrorActionPreference = 'Stop'
$restart = $env:SUPERIOR_UPDATE_RESTART -eq '1'
try {
    $app = Get-Process -Id ([int]$env:SUPERIOR_UPDATE_PID) -ErrorAction SilentlyContinue
    if ($app -and -not $app.WaitForExit(30000)) {
        throw 'Superior did not exit in time.'
    }
    # The NSIS installer stops any remaining superior.exe process. These can be
    # terminal daemons with active sessions, so defer installation in that case.
    if (Get-Process -Name superior -ErrorAction SilentlyContinue) {
        throw 'Close your terminal sessions in Superior before installing the update.'
    }
    $setup = Start-Process -FilePath $env:SUPERIOR_UPDATE_SETUP -ArgumentList '/S', '/NS' -Wait -PassThru
    if ($setup.ExitCode -ne 0) {
        throw "The installer exited with code $($setup.ExitCode)."
    }
} catch {
    if ($restart) {
        Add-Type -AssemblyName System.Windows.Forms
        [void][System.Windows.Forms.MessageBox]::Show($_.Exception.Message, 'Superior update')
    }
} finally {
    Remove-Item -LiteralPath (Split-Path -LiteralPath $env:SUPERIOR_UPDATE_SETUP) -Recurse -Force -ErrorAction SilentlyContinue
    if ($restart -and (-not $app -or $app.HasExited)) {
        Start-Process -FilePath $env:SUPERIOR_UPDATE_EXE
    }
}
