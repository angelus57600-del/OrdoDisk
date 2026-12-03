@echo off
setlocal enabledelayedexpansion
title Installateur OrdoDisk v2.0.0

echo ============================================
echo   Installation de OrdoDisk (Windows x64)
echo ============================================
echo.

set "SRC_DIR=%~dp0"
set "EXE_SRC=%SRC_DIR%..\OrdoDisk.exe"
if not exist "%EXE_SRC%" set "EXE_SRC=%SRC_DIR%OrdoDisk-Windows-x64.exe"
if not exist "%EXE_SRC%" set "EXE_SRC=%SRC_DIR%OrdoDisk.exe"

if not exist "%EXE_SRC%" (
    echo [ERREUR] OrdoDisk.exe introuvable a cote de l'installateur.
    pause
    exit /b 1
)

set "INSTALL_DIR=%LOCALAPPDATA%\OrdoDisk"
if not exist "%INSTALL_DIR%" mkdir "%INSTALL_DIR%"

copy /Y "%EXE_SRC%" "%INSTALL_DIR%\OrdoDisk.exe" >nul
if exist "%SRC_DIR%..\OrdoDisk.ico" copy /Y "%SRC_DIR%..\OrdoDisk.ico" "%INSTALL_DIR%\OrdoDisk.ico" >nul

echo [OK] Fichiers copies dans %INSTALL_DIR%

powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ws = New-Object -ComObject WScript.Shell; " ^
  "$lnk1 = $ws.CreateShortcut([Environment]::GetFolderPath('Desktop') + '\OrdoDisk.lnk'); " ^
  "$lnk1.TargetPath = '%INSTALL_DIR%\OrdoDisk.exe'; " ^
  "$lnk1.WorkingDirectory = '%INSTALL_DIR%'; " ^
  "$lnk1.IconLocation = '%INSTALL_DIR%\OrdoDisk.ico,0'; " ^
  "$lnk1.Description = 'OrdoDisk - Organisateur intelligent de disque'; " ^
  "$lnk1.Save(); " ^
  "$sm = [Environment]::GetFolderPath('Programs') + '\OrdoDisk'; " ^
  "if (-not (Test-Path $sm)) { New-Item -ItemType Directory -Path $sm | Out-Null }; " ^
  "$lnk2 = $ws.CreateShortcut($sm + '\OrdoDisk.lnk'); " ^
  "$lnk2.TargetPath = '%INSTALL_DIR%\OrdoDisk.exe'; " ^
  "$lnk2.WorkingDirectory = '%INSTALL_DIR%'; " ^
  "$lnk2.IconLocation = '%INSTALL_DIR%\OrdoDisk.ico,0'; " ^
  "$lnk2.Save(); " ^
  "ie4uinit.exe -show"

echo [OK] Raccourcis Bureau et Menu Demarrer crees.
echo.
echo Installation terminee ! Lancement de OrdoDisk...
start "" "%INSTALL_DIR%\OrdoDisk.exe"
exit /b 0
