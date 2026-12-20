# Optional Local AI Plugin Installer Script (invoked ONLY when user selects "Plugin AI Cục bộ" during setup)
$ErrorActionPreference = "Stop"

$pluginDir = Join-Path $env:LOCALAPPDATA "local\cctv-super-tauri\plugins\local-ai"
New-Item -ItemType Directory -Force $pluginDir | Out-Null

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host " CCTV Manager - Cài đặt Plugin AI Cục bộ (YOLOX + Pose 33)" -ForegroundColor Cyan
Write-Host "============================================================" -ForegroundColor Cyan

$yoloxUrl = "https://github.com/Megvii-BaseDetection/YOLOX/releases/download/0.1.1rc0/yolox_nano.onnx"
$poseUrl  = "https://storage.googleapis.com/mediapipe-models/pose_landmarker/pose_landmarker_lite/float16/latest/pose_landmarker_lite.task"

$yoloxPath = Join-Path $pluginDir "yolox_nano.onnx"
$posePath  = Join-Path $pluginDir "pose_landmarker_lite.task"

if (-not (Test-Path $yoloxPath)) {
    Write-Host "[1/3] Đang tải mô hình YOLOX Nano ONNX (~3.6 MB)..."
    Invoke-WebRequest -Uri $yoloxUrl -OutFile $yoloxPath -UseBasicParsing
}
if (-not (Test-Path $posePath)) {
    Write-Host "[2/3] Đang tải mô hình MediaPipe Pose 33 khớp (~5.6 MB)..."
    Invoke-WebRequest -Uri $poseUrl -OutFile $posePath -UseBasicParsing
}

Write-Host "[3/3] Kiểm tra môi trường ONNX Runtime DirectML (nếu máy có Python)..."
$py = Get-Command python -ErrorAction SilentlyContinue
if ($py -and $py.Source -notlike "*WindowsApps*") {
    & python -m pip install --quiet --upgrade onnxruntime-directml pillow numpy
    if ($LASTEXITCODE -eq 0) {
        Write-Host "Đã cài đặt onnxruntime-directml thành công!" -ForegroundColor Green
    } else {
        Write-Warning "Không thể tự cài pip onnxruntime-directml (bạn có thể cài sau hoặc dùng ai-worker.exe)."
    }
} else {
    Write-Host "Đã tải xong trọng số ONNX (YOLOX Nano + MediaPipe Pose 33) vào: $pluginDir" -ForegroundColor Green
}
