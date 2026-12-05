@echo off
chcp 65001 >nul
title Ouranos v1.2.4 Weak-Model Alive-Silhouette Edition (Pure-TCP + MCP) + Artismix
cd /d "%~dp0"
echo ====================================================================
echo   Ouranos v1.2.4 Weak-Model Alive-Silhouette Edition (DeepSeek-Flash / Qwen / GLM)
echo   Artismix 3D Viewport  : http://127.0.0.1:7860/
echo   Pure-TCP Weak (推荐)  : tcp://127.0.0.1:7861 (python ouranos_tcp.py / ouranos tcp)
echo   Default MCP (13-Tool) : http://127.0.0.1:7860/mcp
echo   Flagship Override     : http://127.0.0.1:7860/mcp?profile=full
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
ouranos.exe serve --port 7860 --tcp-port 7861 --profile weak %*
pause
