@echo off
chcp 65001 >nul
title Ouranos v1.2.4 Real-Time Engine + Artismix 3D Viewport
cd /d "%~dp0"
echo ====================================================================
echo   Ouranos v1.2.4 Pro + Artismix (MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3)
echo   Artismix 3D Viewport  : http://127.0.0.1:7860/
echo   Ore UI Manual         : http://127.0.0.1:7860/manual
echo   Flagship MCP (49)     : http://127.0.0.1:7860/mcp
echo   Weak Pure-TCP (NDJSON): tcp://127.0.0.1:7861 (ouranos_tcp.py / ouranos tcp)
echo   Weak HTTP MCP (13)    : http://127.0.0.1:7860/mcp?profile=weak
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
ouranos.exe serve --port 7860 %*
pause
