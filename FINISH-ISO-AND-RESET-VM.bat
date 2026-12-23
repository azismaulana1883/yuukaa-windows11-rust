@echo off
title Finish Win11-Yuukaa ISO ^& Reset Clean VM
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\finish-and-reset-vm.ps1"
if errorlevel 1 pause
