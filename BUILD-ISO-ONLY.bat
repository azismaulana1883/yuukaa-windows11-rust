@echo off
title Win11-Yuukaa ISO Builder (Split SWM FAT32 — No VM)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\run-all.ps1" -SkipVm
if errorlevel 1 pause
