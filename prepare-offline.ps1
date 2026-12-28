# Windows x64 development and NSIS packaging. No Python installation required.
$ErrorActionPreference = 'Stop'
$cache = Join-Path $PSScriptRoot 'target\speech'
$runtime = Join-Path $PSScriptRoot 'runtime'
$models = Join-Path $PSScriptRoot 'python\model'
New-Item -ItemType Directory -Force -Path $cache,$runtime,$models | Out-Null

function Get-VerifiedSpeechArchive([string]$Url, [string]$File, [string]$Digest) {
    if (!(Test-Path -LiteralPath $File) -or (Get-FileHash -LiteralPath $File).Hash -ne $Digest) {
        Invoke-WebRequest -Uri $Url -OutFile $File -UseBasicParsing
    }
    if ((Get-FileHash -LiteralPath $File).Hash -ne $Digest) {
        throw "Unexpected SHA-256 for $File"
    }
}

$archive = Join-Path $cache 'vosk.zip'
Get-VerifiedSpeechArchive 'https://files.pythonhosted.org/packages/c0/4c/deb0861f7da9696f8a255f1731bb73e9412cca29c4b3888a3fcb2a930a59/vosk-0.3.45-py3-none-win_amd64.whl' $archive '6994ddc68556c7e5730c3b6f6bad13320e3519b13ce3ed2aa25a86724e7c10ac'
Expand-Archive -LiteralPath $archive -DestinationPath $cache -Force
foreach ($dll in 'libvosk.dll','libgcc_s_seh-1.dll','libstdc++-6.dll','libwinpthread-1.dll') {
    $source = Join-Path $cache "vosk\$dll"
    $destination = Join-Path $runtime $dll
    if (!(Test-Path -LiteralPath $destination)) {
        Copy-Item -LiteralPath $source -Destination $destination
    } elseif ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $destination).Hash) {
        throw "A different library already exists at $destination"
    }
}
$model='vosk-model-en-us-0.22-lgraph'
if (!(Test-Path -LiteralPath (Join-Path $models "$model\am\final.mdl"))) {
    $archive = Join-Path $cache 'model.zip'
    Get-VerifiedSpeechArchive "https://alphacephei.com/vosk/models/$model.zip" $archive 'D9838B4AAA82A75C4A17F5ACA300EACA129AAAB2A7CBF951BAFBB500EB9C4334'
    Expand-Archive -LiteralPath $archive -DestinationPath $models
}
Get-VerifiedSpeechArchive 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin' (Join-Path $runtime 'ggml-base.en.bin') 'a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002'
Write-Output 'Offline Vosk and Whisper models ready.'
