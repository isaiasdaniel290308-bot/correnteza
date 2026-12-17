@echo off
chcp 65001 >nul
title Correnteza - compilando
cd /d "%~dp0"

where node >nul 2>nul || (
  echo [x] Node.js nao encontrado. Instale em https://nodejs.org ^(versao LTS^) e rode de novo.
  pause & exit /b 1
)
where cargo >nul 2>nul || (
  echo [x] Rust nao encontrado. Instale em https://rustup.rs e rode de novo.
  echo     ^(o instalador pede o "Visual Studio Build Tools" com C++; aceite^)
  pause & exit /b 1
)

echo [1/2] Instalando dependencias...
call npm install || (pause & exit /b 1)

echo [2/2] Compilando ^(a primeira vez demora uns minutos^)...
call npm run tauri build || (pause & exit /b 1)

echo.
echo Pronto! O instalador esta em:
echo   src-tauri\target\release\bundle\nsis\
explorer "src-tauri\target\release\bundle\nsis"
pause
