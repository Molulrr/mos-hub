@echo off
title MoS Hub: Hintergrund-Bauen entfernen
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-watcher-remove.ps1"
