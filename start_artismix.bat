@echo off
chcp 65001 >nul
title Ouranos v1.0.10 Open Source + Artismix 3D Viewport
cd /d "%~dp0"
set BIN=ouranos.exe
if exist "target\release\ouranos.exe" set BIN=target\release\ouranos.exe
echo ====================================================================
echo   Ouranos v1.0.10 Open Source + Artismix 3D Viewport
echo   Artismix 3D Viewport : http://127.0.0.1:7860/
echo   Native MCP Endpoint  : http://127.0.0.1:7860/mcp
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
"%BIN%" serve --port 7860
pause
