@echo off
chcp 65001 >nul
title Ouranos v1.2.1 Weak-Model Guided Edition + Artismix 3D Viewport
cd /d "%~dp0"
echo ====================================================================
echo   Ouranos v1.2.1 Weak-Model Guided Edition (DeepSeek-Flash / Qwen / GLM / Lite)
echo   Artismix 3D Viewport  : http://127.0.0.1:7860/
echo   Default MCP (13-Tool) : http://127.0.0.1:7860/mcp
echo   Flagship Override     : http://127.0.0.1:7860/mcp?profile=full
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
ouranos.exe serve --port 7860 --profile weak
pause
