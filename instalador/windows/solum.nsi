; SPDX-License-Identifier: GPL-3.0-or-later
; Instalador de Solum para Windows. Se arma con armar.sh, que define VERSION, CARPETA y SALIDA.
; Instala para la persona que lo ejecuta, sin pedir permisos de administración.

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!include MUI2.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh
!include FileFunc.nsh

!define CLAVE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Solum"
!define CLASES "Software\Classes"
!define TIPO "Solum.Proyecto"

Name "Solum"
OutFile "${SALIDA}"
InstallDir "$LOCALAPPDATA\Programs\Solum"
InstallDirRegKey HKCU "${CLAVE}" "InstallLocation"
BrandingText "Solum ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=0 "ProductName" "Solum"
VIAddVersionKey /LANG=0 "FileDescription" "Instalador de Solum"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "LegalCopyright" "GPL-3.0-or-later"

!define MUI_ICON "${ICONO}"
!define MUI_UNICON "${ICONO}"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${COSTADO}"
!define MUI_ABORTWARNING
; Sin el recuadro de descripciones, los nombres entran completos.
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\solum-app.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir Solum"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Spanish"

; Windows no deja escribir un programa abierto: se prueba antes de tocar nada.
!macro ESPERAR_CERRADO
  ${Do}
    ClearErrors
    ${IfNot} ${FileExists} "$INSTDIR\solum-app.exe"
      ${ExitDo}
    ${EndIf}
    FileOpen $0 "$INSTDIR\solum-app.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Solum está abierto. Guardá tu trabajo, cerralo y probá de nuevo." /SD IDCANCEL IDRETRY +3
    SetErrorLevel 2
    Quit
  ${Loop}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Solum necesita Windows 10 o posterior, de 64 bits." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
FunctionEnd

Section "Solum" SecPrograma
  SectionIn RO
  !insertmacro ESPERAR_CERRADO
  SetOutPath "$INSTDIR"
  File "${CARPETA}\solum-app.exe"
  File "${CARPETA}\solum.exe"
  File "${CARPETA}\LICENSE.txt"
  File "${CARPETA}\Inter-OFL.txt"
  File "${CARPETA}\licencias-de-terceros.txt"
  File "${CARPETA}\codigo-fuente.zip"
  WriteUninstaller "$INSTDIR\desinstalar.exe"

  CreateShortcut "$SMPROGRAMS\Solum.lnk" "$INSTDIR\solum-app.exe"

  WriteRegStr HKCU "${CLAVE}" "DisplayName" "Solum"
  WriteRegStr HKCU "${CLAVE}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${CLAVE}" "DisplayIcon" "$INSTDIR\solum-app.exe"
  WriteRegStr HKCU "${CLAVE}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${CLAVE}" "UninstallString" '"$INSTDIR\desinstalar.exe"'
  WriteRegStr HKCU "${CLAVE}" "QuietUninstallString" '"$INSTDIR\desinstalar.exe" /S'
  WriteRegDWORD HKCU "${CLAVE}" "NoModify" 1
  WriteRegDWORD HKCU "${CLAVE}" "NoRepair" 1
SectionEnd

Section "Abrir los archivos .slm con doble clic" SecTipo
  WriteRegStr HKCU "${CLASES}\${TIPO}" "" "Proyecto de Solum"
  WriteRegStr HKCU "${CLASES}\${TIPO}\DefaultIcon" "" "$INSTDIR\solum-app.exe,0"
  WriteRegStr HKCU "${CLASES}\${TIPO}\shell\open\command" "" '"$INSTDIR\solum-app.exe" "%1"'
  WriteRegStr HKCU "${CLASES}\.slm\OpenWithProgids" "${TIPO}" ""
  WriteRegStr HKCU "${CLASES}\.slm" "" "${TIPO}"
  ${RefreshShellIcons}
SectionEnd

Section "Ejemplos" SecEjemplos
  SetOutPath "$INSTDIR\ejemplos"
  ; Quedan de solo lectura: lo que se cambie en un ejemplo se guarda con otro nombre y no se pisa al actualizar.
  !include "${CARPETA}\ejemplos-poner.nsh"
  SetOutPath "$INSTDIR"
SectionEnd

Section /o "Acceso directo en el escritorio" SecEscritorio
  CreateShortcut "$DESKTOP\Solum.lnk" "$INSTDIR\solum-app.exe"
SectionEnd

Section "-Tamaño"
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${CLAVE}" "EstimatedSize" $0
SectionEnd

; Borra solo lo que puso el instalador: si alguien guardó un proyecto en la carpeta, queda.
Section "Uninstall"
  !insertmacro ESPERAR_CERRADO
  !include "${CARPETA}\ejemplos-sacar.nsh"
  RMDir "$INSTDIR\ejemplos"
  Delete "$INSTDIR\solum-app.exe"
  Delete "$INSTDIR\solum.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\Inter-OFL.txt"
  Delete "$INSTDIR\licencias-de-terceros.txt"
  Delete "$INSTDIR\codigo-fuente.zip"
  Delete "$INSTDIR\desinstalar.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\Solum.lnk"
  Delete "$DESKTOP\Solum.lnk"

  DeleteRegValue HKCU "${CLASES}\.slm\OpenWithProgids" "${TIPO}"
  DeleteRegKey /ifempty HKCU "${CLASES}\.slm\OpenWithProgids"
  ; Otro programa pudo quedarse con la extensión después: en ese caso no se toca.
  ReadRegStr $0 HKCU "${CLASES}\.slm" ""
  ${If} $0 == "${TIPO}"
    DeleteRegValue HKCU "${CLASES}\.slm" ""
  ${EndIf}
  DeleteRegKey /ifempty HKCU "${CLASES}\.slm"
  DeleteRegKey HKCU "${CLASES}\${TIPO}"
  DeleteRegKey HKCU "${CLAVE}"
  ${RefreshShellIcons}
SectionEnd
