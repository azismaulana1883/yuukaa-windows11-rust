@echo off
title Win11-Yuukaa ISO Builder ^& Hyper-V VM Launcher
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\run-all.ps1"
if errorlevel 1 pause
