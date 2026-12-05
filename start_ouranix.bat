@echo off
chcp 65001 >nul
title Ouranix v1.2.4 Studio Real-Time Engine
cd /d "%~dp0"
echo ====================================================================
echo   Ouranix v1.2.4 Pro (MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3)
echo   Ouranix Studio 3D Viewport  : http://127.0.0.1:7860/
echo   Ore UI Manual         : http://127.0.0.1:7860/manual
echo   Flagship MCP (49)     : http://127.0.0.1:7860/mcp
echo   Weak Pure-TCP (NDJSON): tcp://127.0.0.1:7861 (ouranix_tcp.py / ouranix tcp)
echo   Weak HTTP MCP (13)    : http://127.0.0.1:7860/mcp?profile=weak
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
ouranix.exe serve --port 7860 %*
pause
