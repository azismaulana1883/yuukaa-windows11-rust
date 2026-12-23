@echo off
title Win11-Yuukaa Boot Installed VM
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start-vm.ps1"
if errorlevel 1 pause
