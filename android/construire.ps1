# Windows, PowerShell 5.1 ou 7. Le SDK et le NDK restent hors du dépôt.
[CmdletBinding()]
param(
    [string]$Sdk = $env:ANDROID_HOME,
    [string]$Ndk = $env:ANDROID_NDK_ROOT,
    [string]$Java = $env:JAVA_HOME,
    [string]$Keystore = (Join-Path $env:LOCALAPPDATA 'TableauBordPublic\signature.p12'),
    [string]$AliasCle = 'tableau',
    [switch]$Installer
)
$ErrorActionPreference = 'Stop'
$racine = Split-Path -Parent $PSScriptRoot
if (!$Sdk) { $Sdk = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
if (!$Ndk) { $Ndk = Join-Path $Sdk 'ndk\27.3.13750724' }
if (!$Java) { $Java = Split-Path -Parent (Split-Path -Parent (Get-Command javac.exe -ErrorAction Stop).Source) }
$outils = Join-Path $Sdk 'build-tools\35.0.1'
$plateforme = Join-Path $Sdk 'platforms\android-35\android.jar'
$llvm = Join-Path $Ndk 'toolchains\llvm\prebuilt\windows-x86_64\bin'
$adb = Join-Path $Sdk 'platform-tools\adb.exe'
$keystore = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Keystore)
$cible = if ($env:CARGO_TARGET_DIR) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($env:CARGO_TARGET_DIR) } else { Join-Path $racine 'target' }
$sortie = Join-Path $cible 'distribution'
$travail = Join-Path $cible ('assemblage-' + [guid]::NewGuid().ToString('N').Substring(0,8))
$apk = Join-Path $sortie 'Tableau-de-bord.apk'

function Confirmer-Outil([string]$Etape) {
    if ($LASTEXITCODE -ne 0) { throw "Échec de $Etape (code $LASTEXITCODE)." }
}
$requis = @($plateforme, "$outils\aapt.exe", "$outils\zipalign.exe", "$outils\lib\apksigner.jar",
    "$outils\lib\d8.jar", "$llvm\clang.exe", "$llvm\clang++.exe", "$llvm\llvm-ar.exe",
    "$Java\bin\java.exe", "$Java\bin\javac.exe", "$Java\bin\keytool.exe")
if ($Installer) { $requis += $adb }
foreach ($fichier in $requis) {
    if (!(Test-Path -LiteralPath $fichier -PathType Leaf)) { throw "Outil absent, consulte le README. Fichier attendu $fichier" }
}
if ($Keystore.StartsWith($racine + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Conserve la clé en dehors des sources.'
}
$variables = @{
    CARGO_TARGET_DIR = $cible
    CC_aarch64_linux_android = "$llvm\clang.exe"
    CXX_aarch64_linux_android = "$llvm\clang++.exe"
    AR_aarch64_linux_android = "$llvm\llvm-ar.exe"
    CFLAGS_aarch64_linux_android = '--target=aarch64-linux-android26'
    CXXFLAGS_aarch64_linux_android = '--target=aarch64-linux-android26'
    CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$llvm\clang.exe"
    CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = '-Clink-arg=--target=aarch64-linux-android26 -Clink-arg=-Wl,-z,max-page-size=16384'
}
$avant = @{}
Push-Location -LiteralPath $racine
try {
    foreach ($k in $variables.Keys) {
        $avant[$k] = [Environment]::GetEnvironmentVariable($k, 'Process')
        [Environment]::SetEnvironmentVariable($k, $variables[$k], 'Process')
    }
    & cargo build --locked --release --lib --target aarch64-linux-android
    Confirmer-Outil 'Cargo'
    $bibliotheque = Join-Path $cible 'aarch64-linux-android\release\libtableau_de_bord.so'
    New-Item -ItemType Directory -Force -Path "$travail\classes", "$travail\lib\arm64-v8a", $sortie | Out-Null
    $sources = @(Get-ChildItem -LiteralPath "$racine\android\java" -Recurse -Filter '*.java' -File | ForEach-Object { $_.FullName })
    & "$Java\bin\javac.exe" -nowarn -encoding UTF-8 -source 8 -target 8 -bootclasspath $plateforme -d "$travail\classes" @sources
    Confirmer-Outil 'javac'
    $classes = @(Get-ChildItem -LiteralPath "$travail\classes" -Recurse -Filter '*.class' -File | ForEach-Object { $_.FullName })
    & "$Java\bin\java.exe" -cp "$outils\lib\d8.jar" com.android.tools.r8.D8 --release --min-api 26 --lib $plateforme --output $travail @classes
    Confirmer-Outil 'D8'
    & "$outils\aapt.exe" package -f -F "$travail\base.apk" -M "$racine\android\AndroidManifest.xml" -I $plateforme -S "$racine\android\res"
    Confirmer-Outil 'aapt'
    Copy-Item -LiteralPath $bibliotheque -Destination "$travail\lib\arm64-v8a\"
    Push-Location -LiteralPath $travail
    try {
        & "$outils\aapt.exe" add base.apk classes.dex lib/arm64-v8a/libtableau_de_bord.so | Out-Null
        Confirmer-Outil 'aapt add'
    } finally { Pop-Location }
    & "$outils\zipalign.exe" -f -P 16 4 "$travail\base.apk" "$travail\aligne.apk"
    Confirmer-Outil 'zipalign'

    # La saisie se fait dans les outils du JDK. En compilation automatisée, la variable
    # TDB_SIGNATURE est facultative et ne doit jamais être inscrite dans le dépôt.
    $creation = @()
    $signature = @()
    if ($env:TDB_SIGNATURE) {
        $creation = @('-storepass:env','TDB_SIGNATURE')
        $signature = @('--ks-pass','env:TDB_SIGNATURE')
    }
    if (!(Test-Path -LiteralPath $Keystore)) {
        New-Item -ItemType Directory -Path (Split-Path -Parent $Keystore) -Force | Out-Null
        Write-Host "Création de ta clé locale dans $Keystore. Conserve une sauvegarde privée."
        & "$Java\bin\keytool.exe" -genkeypair -keystore $Keystore -storetype PKCS12 -alias $AliasCle -keyalg RSA -keysize 3072 -validity 10000 -dname 'CN=Tableau de bord' @creation
        Confirmer-Outil 'keytool'
    }
    & "$Java\bin\java.exe" -jar "$outils\lib\apksigner.jar" sign --ks $Keystore --ks-key-alias $AliasCle @signature --out $apk "$travail\aligne.apk"
    Confirmer-Outil 'signature'
    & "$Java\bin\java.exe" -jar "$outils\lib\apksigner.jar" verify $apk
    Confirmer-Outil 'vérification de la signature'
    Write-Host "APK vérifié dans $apk"
    if ($Installer) {
        & $adb install -r $apk
        Confirmer-Outil 'installation USB'
        & $adb shell am start -n fr.tableaudebord.publicapp/.Principale
        Confirmer-Outil 'ouverture'
    }
} finally {
    foreach ($k in $avant.Keys) { [Environment]::SetEnvironmentVariable($k, $avant[$k], 'Process') }
    Pop-Location
}
