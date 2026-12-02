# DeskList mailbox client for a Windows bot. Never prints DESKLIST_BOT_KEY.
# Usage matches skill/add-to-widget. Requires Windows PowerShell 5+ and curl.exe.
$ErrorActionPreference = "Stop"

function Die([string]$Message) {
    Write-Error "add-to-widget: $Message"
    exit 2
}

function Fail([string]$Message) {
    Write-Error "add-to-widget: $Message"
    exit 1
}

function Redact([string]$Text) {
    $key = $env:DESKLIST_BOT_KEY
    if ([string]::IsNullOrEmpty($key)) { return $Text }
    return $Text.Replace($key, "[redacted]")
}

function Require-Env {
    if ([string]::IsNullOrWhiteSpace($env:DESKLIST_API_URL)) { Die "DESKLIST_API_URL is not set" }
    if ([string]::IsNullOrWhiteSpace($env:DESKLIST_BOT_KEY)) { Die "DESKLIST_BOT_KEY is not set" }
    if ([string]::IsNullOrWhiteSpace($env:DESKLIST_BOT_NAME)) { Die "DESKLIST_BOT_NAME is not set" }
    $env:DESKLIST_API_URL = $env:DESKLIST_API_URL.TrimEnd("/")
}

function Get-Idemp([string]$Title, [string]$Asked) {
    $day = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd")
    $norm = {
        param($Value)
        return ([regex]::Replace($Value.Trim().ToLowerInvariant(), "\s+", " "))
    }
    $raw = "{0}|{1}|{2}|{3}" -f $env:DESKLIST_BOT_NAME, $day, (& $norm $Title), (& $norm $Asked)
    $bytes = [Text.Encoding]::UTF8.GetBytes($raw)
    $hash = [Security.Cryptography.SHA256]::Create().ComputeHash($bytes)
    return ([BitConverter]::ToString($hash) -replace "-", "").ToLowerInvariant()
}

function Invoke-DeskList([string]$Method, [string]$Path, [string]$Body, [string]$Idemp) {
    Require-Env
    $url = "$($env:DESKLIST_API_URL)$Path"
    $args = @(
        "-sS", "-X", $Method,
        "-H", "Accept: application/json",
        "-H", "Authorization: Bearer $($env:DESKLIST_BOT_KEY)",
        "-w", "%{http_code}"
    )
    if ($Idemp) { $args += @("-H", "Idempotency-Key: $Idemp") }
    $tmp = New-TemporaryFile
    if ($Body) {
        $args += @("-H", "Content-Type: application/json", "--data-binary", $Body, "-o", $tmp.FullName)
    } else {
        $args += @("-o", $tmp.FullName)
    }
    $code = & curl.exe @args $url 2>&1 | Out-String
    $text = Get-Content -Raw -Path $tmp.FullName
    Remove-Item $tmp.FullName -Force
    $code = $code.Trim()
    if ($code -notmatch "^\d{3}$") { Fail (Redact "request failed $code") }
    if ([int]$code -ge 400) { Fail (Redact "mailbox returned HTTP $code $($text)") }
    return $text
}

if ($args.Count -lt 1 -or $args[0] -in @("-h", "--help")) {
    Write-Output "usage: add-to-widget.ps1 add|add-batch|list|done|snooze|show (see skill/add-to-widget)"
    exit 0
}

switch ($args[0]) {
    "add" {
        $title = ""; $asked = ""; $due = ""; $remind = ""; $priority = ""; $notes = ""; $idemp = ""
        for ($i = 1; $i -lt $args.Count; $i++) {
            switch ($args[$i]) {
                "--title" { $title = $args[++$i] }
                "--asked" { $asked = $args[++$i] }
                "--due" { $due = $args[++$i] }
                "--remind" { $remind = $args[++$i] }
                "--priority" { $priority = $args[++$i] }
                "--notes" { $notes = $args[++$i] }
                "--idemp" { $idemp = $args[++$i] }
                default { Die "unknown option $($args[$i])" }
            }
        }
        if ([string]::IsNullOrWhiteSpace($title)) { Die "--title is required" }
        if ([string]::IsNullOrWhiteSpace($asked)) { Die "--asked is required; refusing to call the API" }
        if ([string]::IsNullOrWhiteSpace($idemp)) { $idemp = Get-Idemp $title $asked }
        $payload = [ordered]@{
            title = $title.Trim()
            asked_in_chat = $asked.Trim()
            requested_by = "Bro"
            idempotency_key = $idemp
        }
        if ($notes) { $payload.notes = $notes }
        if ($due) { $payload.due_at = $due }
        if ($remind) { $payload.remind_at = $remind }
        if ($priority) { $payload.priority = $priority }
        $json = $payload | ConvertTo-Json -Compress
        $response = Invoke-DeskList "POST" "/items" $json $idemp
        $obj = $response | ConvertFrom-Json
        $state = if ($obj.duplicate) { "duplicate" } else { "created" }
        Write-Output "$state $($obj.item.id) $($obj.item.title)"
    }
    "add-batch" {
        $file = $args[1]
        if (-not (Test-Path $file)) { Die "batch file not found" }
        $data = Get-Content -Raw -Path $file | ConvertFrom-Json
        $items = @()
        foreach ($item in $data.items) {
            if ([string]::IsNullOrWhiteSpace($item.asked_in_chat)) {
                Die "an item is missing asked_in_chat; refusing to call the API"
            }
            $key = $item.idempotency_key
            if ([string]::IsNullOrWhiteSpace($key)) { $key = Get-Idemp $item.title $item.asked_in_chat }
            $row = [ordered]@{
                title = "$($item.title)".Trim()
                asked_in_chat = "$($item.asked_in_chat)".Trim()
                requested_by = "Bro"
                idempotency_key = $key
            }
            $items += $row
        }
        $json = @{ items = $items } | ConvertTo-Json -Compress -Depth 6
        $response = Invoke-DeskList "POST" "/items" $json ""
        Write-Output (Redact $response)
    }
    "list" {
        $status = "open"
        for ($i = 1; $i -lt $args.Count; $i++) {
            if ($args[$i] -eq "--status") { $status = $args[++$i] }
        }
        Write-Output (Redact (Invoke-DeskList "GET" "/items?status=$status" "" ""))
    }
    "done" {
        if ($args.Count -lt 2) { Die "usage: done <id>" }
        Write-Output (Redact (Invoke-DeskList "PATCH" "/items/$($args[1])" '{"status":"done"}' ""))
    }
    "snooze" {
        if ($args.Count -lt 3) { Die "usage: snooze <id> 15m|1h|tomorrow" }
        if ($args[2] -notin @("15m", "1h", "tomorrow")) { Die "snooze must be 15m, 1h, or tomorrow" }
        $body = '{"for":"' + $args[2] + '"}'
        Write-Output (Redact (Invoke-DeskList "POST" "/items/$($args[1])/snooze" $body ""))
    }
    "show" {
        if ($args.Count -lt 2) { Die "usage: show <id>" }
        Write-Output (Redact (Invoke-DeskList "GET" "/items/$($args[1])" "" ""))
    }
    default { Die "unknown command $($args[0])" }
}
