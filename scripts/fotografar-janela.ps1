# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Yago Roberto Reis Costa
# Fotografa a janela como ela aparece na tela, com o Mica e a barra de título, nos dois temas. O autoteste não vê a
# transparência, porque captura só o desenho da janela. Uso: fotografar-janela.ps1 <documentos.exe> <pasta das fotos>
param([string]$exe, [string]$saida)
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force $saida | Out-Null
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force } catch { "resolução: $_" }
Set-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" EnableTransparency 1
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace W -Name U -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, int[] r);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool IsIconic(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr h, int n);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, System.IntPtr e);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(uint a, uint b, string c, uint d);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr SendMessageTimeoutW(System.IntPtr h, uint m, System.IntPtr w, string l, uint f, uint t, ref System.IntPtr r);
"@
[W.U]::SetProcessDPIAware() | Out-Null
# Um papel de parede forte, para ver a cor dele no Mica
$papel = "$env:RUNNER_TEMP/papel.bmp"
$b = New-Object System.Drawing.Bitmap 1920, 1080
[System.Drawing.Graphics]::FromImage($b).Clear([System.Drawing.Color]::OrangeRed)
$b.Save($papel, [System.Drawing.Imaging.ImageFormat]::Bmp)
[W.U]::SystemParametersInfoW(20, 0, $papel, 3) | Out-Null
$fim = [IntPtr]::Zero
[W.U]::SendMessageTimeoutW([IntPtr]0xFFFF, 0x1A, [IntPtr]::Zero, "ImmersiveColorSet", 2, 2000, [ref]$fim) | Out-Null
"Windows: $([Environment]::OSVersion.Version); tela: $([System.Windows.Forms.Screen]::PrimaryScreen.Bounds)"
# A cor azul de fábrica, que o servidor não traz
$cor = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"
New-Item $cor -Force | Out-Null
Set-ItemProperty $cor AccentPalette ([byte[]](0x99,0xeb,0xff,0,0x4c,0xc2,0xff,0,0,0x91,0xf8,0,0,0x78,0xd4,0,0,0x67,0xc0,0,0,0x3e,0x92,0,0,0x1a,0x68,0,0xf7,0x63,0x0c,0)) -Type Binary

# O MuPDF refaz sozinho a tabela que falta neste PDF
$pdf = "$env:RUNNER_TEMP/Contrato de exemplo.pdf"
$texto = "BT /F 24 Tf 60 760 Td (Contrato de exemplo) Tj 0 -40 Td /F 12 Tf (O locador cede ao inquilino o imovel descrito no anexo A.) Tj ET"
Set-Content -Encoding ascii $pdf @"
%PDF-1.7
1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj
2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj
3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>> endobj
4 0 obj <</Length $($texto.Length)>> stream
$texto
endstream endobj
5 0 obj <</Type/Font/Subtype/Type1/BaseFont/Helvetica>> endobj
trailer <</Root 1 0 R>>
"@

function Clicar($x, $y) {
  [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point $x, $y
  Start-Sleep -Milliseconds 300
  [W.U]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
  # Uma pessoa não solta o botão na hora
  Start-Sleep -Milliseconds 120
  [W.U]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep 1
}

$erros = @()
foreach ($tema in "claro", "escuro") {
  $dados = "$env:RUNNER_TEMP/dados $tema"
  New-Item -ItemType Directory -Force "$dados/dados" | Out-Null
  Set-Content -Encoding utf8NoBOM "$dados/dados/preferencias.txt" "tema=$tema`nmica=sim`nlargura=1280`naltura=800"
  $env:DOCUMENTOS_DADOS = $dados
  $p = Start-Process -FilePath $exe -ArgumentList "`"$pdf`"" -PassThru
  Start-Sleep 5
  $p.Refresh()
  if ($p.HasExited) { Write-Error "a janela fechou: $($p.ExitCode)" }
  [W.U]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
  $r = New-Object int[] 4
  [W.U]::GetWindowRect($p.MainWindowHandle, $r) | Out-Null
  "janela: $($r -join ' ')"
  function Fotografar($nome) {
    $b = New-Object System.Drawing.Bitmap ($r[2] - $r[0]), ($r[3] - $r[1])
    $g = [System.Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($r[0], $r[1], 0, 0, $b.Size)
    $b.Save("$saida/$nome $tema.png")
    # No registro do CI também, para conferir de um lugar que não baixa os arquivos do GitHub
    $m = New-Object System.IO.MemoryStream
    $b.Save($m, [System.Drawing.Imaging.ImageFormat]::Png)
    "IMAGEM $nome $tema"
    [Convert]::ToBase64String($m.ToArray(), "InsertLineBreaks")
    "FIM"
    "fundo: $($b.GetPixel(600, 20)), menu: $($b.GetPixel(100, 400))"
    # O botão de minimizar é um traço só. Com dois, o Windows está desenhando os botões dele atrás dos nossos
    $tracos = 0; $antes = $false; $fundo = $b.GetPixel($b.Width - 140, 12)
    for ($y = 4; $y -lt 38; $y++) {
      $c = $b.GetPixel($b.Width - 123, $y)
      $agora = [Math]::Abs($c.R - $fundo.R) + [Math]::Abs($c.G - $fundo.G) + [Math]::Abs($c.B - $fundo.B) -gt 90
      if ($agora -and -not $antes) { $tracos++ }
      $antes = $agora
    }
    if ($tracos -ne 1) { $script:erros += "$nome $tema`: o botão de minimizar tem $tracos traços" }
  }
  Start-Sleep 1
  Fotografar "1 documento"
  Clicar ($r[0] + 30) ($r[1] + 66)
  Fotografar "2 recentes"
  # Digitar redesenha só o campo: o Mica em volta tem de continuar certo
  Clicar ($r[0] + 900) ($r[1] + 82)
  [System.Windows.Forms.SendKeys]::SendWait("contrato")
  Start-Sleep 1
  Fotografar "3 pesquisa"
  Clicar ($r[0] + 30) ($r[3] - 30)
  Fotografar "4 configurações"
  Clicar ($r[0] + 30) ($r[1] + 106)
  Fotografar "5 ferramentas"
  Clicar ($r[0] + 30) ($r[1] + 146)
  Fotografar "6 conversor"
  # O menu da janela. Depois, minimizar, e fechar pelo Alt+F4 e pelo botão
  [System.Windows.Forms.SendKeys]::SendWait("% ")
  Start-Sleep 1
  Fotografar "7 menu da janela"
  [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
  Start-Sleep 1
  # Várias vezes, para pegar uma falha que só acontece de vez em quando
  foreach ($vez in 1..5) {
    if ([W.U]::GetForegroundWindow() -ne $p.MainWindowHandle) { "$tema, vez $vez`: a janela não está na frente" }
    if ($vez -eq 1) { Fotografar "8 antes de minimizar" }
    Clicar ($r[2] - 8 - 115) ($r[1] + 18)
    if (-not [W.U]::IsIconic($p.MainWindowHandle)) {
      Fotografar "9 não minimizou $vez"
      $erros += "$tema, vez $vez`: o botão não minimizou a janela"
    }
    [W.U]::ShowWindow($p.MainWindowHandle, 9) | Out-Null
    [W.U]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
    Start-Sleep 1
  }
  if ($tema -eq "claro") { [System.Windows.Forms.SendKeys]::SendWait("%{F4}") } else { Clicar ($r[2] - 8 - 23) ($r[1] + 18) }
  if (-not $p.WaitForExit(5000)) {
    Fotografar "9 não fechou"
    $erros += "$tema`: a janela não fechou"
    Stop-Process -Id $p.Id
  }
}
if ($erros) { Write-Error ($erros -join "`n") }
