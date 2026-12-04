@echo off
chcp 65001 >nul
title Ouranos Real-Time Engine + Artismix 3D Viewport
cd /d "%~dp0"
echo ====================================================================
echo   Ouranos v1.1.3 Pro + Artismix (MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3 + Litematica v7)
echo   Artismix 3D Viewport : http://127.0.0.1:7860/
echo   Ore UI Manual        : http://127.0.0.1:7860/manual
echo   Native MCP Endpoint  : http://127.0.0.1:7860/mcp
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
ouranos.exe serve --port 7860
pause
