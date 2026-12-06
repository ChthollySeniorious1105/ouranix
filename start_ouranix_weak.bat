@echo off
chcp 65001 >nul
title Ouranix v1.3.1 Weak-Model Alive-Silhouette Edition (Pure-TCP + MCP)
cd /d "%~dp0"
echo ====================================================================
echo   Ouranix v1.3.1 Weak-Model Alive-Silhouette Edition (DeepSeek-Flash / Qwen / GLM)
echo   Ouranix Studio 3D Viewport  : http://127.0.0.1:7860/
echo   Pure-TCP Weak (推荐)  : tcp://127.0.0.1:7861 (python ouranix_tcp.py / ouranix tcp)
echo   Default MCP (13-Tool) : http://127.0.0.1:7860/mcp
echo   Flagship Override     : http://127.0.0.1:7860/mcp?profile=full
echo ====================================================================
echo.
start "" "http://127.0.0.1:7860/"
ouranix.exe serve --port 7860 --tcp-port 7861 --profile weak %*
pause
