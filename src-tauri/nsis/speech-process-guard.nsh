; App-owned lifecycle policy: observing a file owner never authorizes closing it.
; Tauri includes installerHooks after utils.nsh and before either macro expansion.
!ifndef SPEECH_PROCESS_GUARD_INCLUDED
!define SPEECH_PROCESS_GUARD_INCLUDED
!ifmacrondef CheckIfAppIsRunning
  !error "Speech process guard must be included after Tauri utils.nsh"
!endif
!macroundef CheckIfAppIsRunning

!macro CheckIfAppIsRunning executablePath productName
  !define SpeechProcessGuardId ${__LINE__}
  Push $0
  Push $1
  Push $2
  Push $3
  Push $R0
  Push $R1
  StrCpy $R1 "SPEECH_PROCESS_GUARD:START_FAILED"
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 == ""
    Goto speech_guard_block_${SpeechProcessGuardId}
  ${EndIf}
  !insertmacro RestartManager_RegisterFile $R0 "${executablePath}"
  ${If} $0 != 0
    StrCpy $R1 "SPEECH_PROCESS_GUARD:REGISTER_FAILED"
    Goto speech_guard_end_block_${SpeechProcessGuardId}
  ${EndIf}
  ; The list starts with zero capacity. Only explicit empty success is allowed.
  StrCpy $1 0
  StrCpy $2 0
  StrCpy $3 0
  System::Call 'RSTRTMGR::RmGetList(i R0, *i 0 r1, *i 0 r2, p 0, *i 0 r3) i .r0'
  ${If} $0 != 0
  ${OrIf} $1 != 0
  ${OrIf} $2 != 0
  ${OrIf} $3 != 0
    StrCpy $R1 "SPEECH_PROCESS_GUARD:RESOURCE_BUSY_OR_UNKNOWN"
    Goto speech_guard_end_block_${SpeechProcessGuardId}
  ${EndIf}
  System::Call 'RSTRTMGR::RmEndSession(i R0) i .r0'
  ${If} $0 != 0
    StrCpy $R1 "SPEECH_PROCESS_GUARD:END_FAILED"
    Goto speech_guard_block_${SpeechProcessGuardId}
  ${EndIf}
  Goto speech_guard_done_${SpeechProcessGuardId}
  speech_guard_end_block_${SpeechProcessGuardId}:
    !insertmacro RestartManager_EndSession $R0
  speech_guard_block_${SpeechProcessGuardId}:
    DetailPrint $R1
    Pop $R1
    Pop $R0
    Pop $3
    Pop $2
    Pop $1
    Pop $0
    SetErrorLevel 1602
    Abort "Speech Production files are in use or their process state is unknown. No application was closed. Review the recorded state before another attempt."
  speech_guard_done_${SpeechProcessGuardId}:
    Pop $R1
    Pop $R0
    Pop $3
    Pop $2
    Pop $1
    Pop $0
  !undef SpeechProcessGuardId
!macroend
!endif
