@echo off
cd /d "%~dp0"

call npm.cmd --prefix frontend run desktop:build

pause