@echo off
title MoS Hub: GitHub-Secret vorbereiten
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0github-secret.ps1"
