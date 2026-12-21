@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"

if not "%~1"=="" goto :cli_dispatch

:menu
cls
echo ============================================================
echo              TasbeehPlus - Control Center
echo ============================================================
echo   1. Launch TasbeehPlus Desktop App (dev)
echo   2. Build Solution (build)
echo   3. Run Unit Tests (test)
echo   4. Download Base VAD and Speaker ONNX Models (download-models)
echo   5. Fetch External Arabic + Multi-Voice Dhikr Data (fetch-data)
echo   6. Segment Raw Audio and Build Balanced Dataset (segment)
echo   7. Fine-Tune Whisper and Export ONNX (train)
echo   8. Train Closed-Set Acoustic Classifier (train-classifier)
echo   9. Run Accuracy and Bluetooth HFP Benchmark (eval)
echo  10. Full Pipeline: Fetch + Segment + Train + Classifier + Build + Run (all)
echo   0. Exit
echo ============================================================
set /p choice="Select an option [0-10]: "

if "%choice%"=="1" call :action_dev & pause & goto :menu
if "%choice%"=="2" call :action_build & pause & goto :menu
if "%choice%"=="3" call :action_test & pause & goto :menu
if "%choice%"=="4" call :action_download & pause & goto :menu
if "%choice%"=="5" call :action_fetch_data & pause & goto :menu
if "%choice%"=="6" call :action_segment & pause & goto :menu
if "%choice%"=="7" call :action_train & pause & goto :menu
if "%choice%"=="8" call :action_train_classifier & pause & goto :menu
if "%choice%"=="9" call :action_eval & pause & goto :menu
if "%choice%"=="10" call :action_all & pause & goto :menu
if "%choice%"=="0" exit /b 0
goto :menu

:cli_dispatch
if /i "%~1"=="dev"              call :action_dev & exit /b !errorlevel!
if /i "%~1"=="build"            call :action_build & exit /b !errorlevel!
if /i "%~1"=="test"             call :action_test & exit /b !errorlevel!
if /i "%~1"=="download-models"  call :action_download & exit /b !errorlevel!
if /i "%~1"=="fetch-data"       call :action_fetch_data & exit /b !errorlevel!
if /i "%~1"=="segment"          call :action_segment & exit /b !errorlevel!
if /i "%~1"=="train"            call :action_train & exit /b !errorlevel!
if /i "%~1"=="train-classifier" call :action_train_classifier & exit /b !errorlevel!
if /i "%~1"=="eval"             call :action_eval & exit /b !errorlevel!
if /i "%~1"=="all"              call :action_all & exit /b !errorlevel!
echo Unknown command: %~1
echo Usage: TasbeehPlus.bat [dev^|build^|test^|download-models^|fetch-data^|segment^|train^|train-classifier^|eval^|all]
exit /b 1

:action_dev
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\run-app.ps1"
exit /b %errorlevel%

:action_build
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\build-app.ps1"
exit /b %errorlevel%

:action_test
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\run-tests.ps1"
exit /b %errorlevel%

:action_download
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\download-models.ps1"
exit /b %errorlevel%

:action_fetch_data
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\fetch-external-data.ps1"
exit /b %errorlevel%

:action_segment
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\segment-audio.ps1"
exit /b %errorlevel%

:action_train
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\train-whisper.ps1"
exit /b %errorlevel%

:action_train_classifier
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\train-classifier.ps1"
exit /b %errorlevel%

:action_eval
powershell -ExecutionPolicy Bypass -File "%~dp0scripts\eval-accuracy.ps1"
exit /b %errorlevel%

:action_all
call :action_download || exit /b 1
call :action_fetch_data || exit /b 1
call :action_segment || exit /b 1
call :action_train || exit /b 1
call :action_train_classifier || exit /b 1
call :action_build || exit /b 1
call :action_test || exit /b 1
call :action_dev || exit /b 1
exit /b 0
