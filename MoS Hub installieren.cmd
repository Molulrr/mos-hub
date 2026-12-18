@echo off
title MoS Hub installieren
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer\build-install.ps1"
