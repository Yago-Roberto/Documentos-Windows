; SPDX-License-Identifier: GPL-3.0-or-later
; Copyright (C) 2026 Yago Roberto Reis Costa
; Instalador do Documentos, para o Inno Setup 6. Uso: ISCC /DVersao=0.1.0 /DPasta=<pasta portátil> /O<saída> instalador.iss

[Setup]
AppId={{6E0B7A52-3C1D-4F0E-9A57-D0C5E1B7F2A4}
AppName=Documentos
AppVersion={#Versao}
AppVerName=Documentos {#Versao}
AppPublisher=Yago Roberto Reis Costa
AppPublisherURL=https://github.com/Yago-Roberto/Documentos-Windows
VersionInfoVersion={#Versao}
; Só para o usuário, sem pedir administrador
PrivilegesRequired=lowest
DefaultDirName={autopf}\Documentos
DefaultGroupName=Documentos
DisableProgramGroupPage=yes
UsePreviousAppDir=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\app\documentos.ico
UninstallDisplayIcon={app}\documentos.exe
UninstallDisplayName=Documentos
OutputBaseFilename=Documentos-{#Versao}-instalador
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "mesa"; Description: "Criar um atalho na área de trabalho"; Flags: unchecked
Name: "abrircom"; Description: "Acrescentar o Documentos ao ""Abrir com"" do Windows (os programas padrão não mudam)"

[Files]
Source: "{#Pasta}\*"; DestDir: "{app}"; Excludes: "LEIA-ME.txt"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Documentos"; Filename: "{app}\documentos.exe"
Name: "{autodesktop}\Documentos"; Filename: "{app}\documentos.exe"; Tasks: mesa

[Run]
Filename: "{app}\documentos.exe"; Parameters: "--entrar-no-abrir-com"; Tasks: abrircom
Filename: "{app}\documentos.exe"; Description: "Abrir o Documentos"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\documentos.exe"; Parameters: "--sair-do-abrir-com"; RunOnceId: "abrircom"
