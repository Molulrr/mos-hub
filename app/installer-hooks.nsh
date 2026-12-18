; MoS Hub: Ergaenzungen zum Tauri-Installer (NSIS).

!macro NSIS_HOOK_POSTUNINSTALL
  ; Autostart-Eintrag entfernen, den tauri-plugin-autostart anlegt.
  ; Nach einem Update setzt die App ihn beim naechsten Start wieder, falls Autostart an ist.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MoS Hub"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "mos-hub"
!macroend
