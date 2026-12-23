@echo off
title Win11-Yuukaa Hyper-V VM Launcher
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup-vm.ps1"
if errorlevel 1 pause
