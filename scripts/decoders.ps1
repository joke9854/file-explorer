# Takes away what decodes the sound of Dolby and DTS, as newer versions of Windows come without it. Only for the machines of GitHub, which are
# thrown away afterwards: it changes the registry of the whole PC.
if (-not $env:GITHUB_ACTIONS) { throw 'only on a machine of GitHub' }
Add-Type -Namespace Native -Name Rights -MemberDefinition '[DllImport("ntdll.dll")] public static extern int RtlAdjustPrivilege(int which, bool on, bool thread, out bool was);'
function Lose-Decoders {
    $was = $false
    # To take over what belongs to another, and to write it back.
    foreach ($right in 9, 17, 18) { [Native.Rights]::RtlAdjustPrivilege($right, $true, $false, [ref]$was) | Out-Null }
    $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $sounds = 'e06d802c-db46-11cf-b4d1-00805f6cbbea', 'a7fb87af-2d02-42fb-a4d4-05cd93843bdd', 'a2e58eb7-0fa9-48bb-a40c-fa0e156d0645',
        '00000008-0000-0010-8000-00aa00389b71', '00002000-0000-0010-8000-00aa00389b71', '00002001-0000-0010-8000-00aa00389b71', 'e06d8033-db46-11cf-b4d1-00805f6cbbea'
    $root = 'SOFTWARE\Classes\MediaFoundation\Transforms'
    $machine = [Microsoft.Win32.Registry]::LocalMachine
    $gone = 0
    foreach ($id in $machine.OpenSubKey($root).GetSubKeyNames() | Where-Object { $_ -ne 'Categories' }) {
        $key = $machine.OpenSubKey("$root\$id")
        $name, $takes = $key.GetValue(''), $key.GetValue('InputTypes')
        $key.Dispose()
        if ($takes -isnot [byte[]]) { continue }
        # Pairs of what it is in general and what in particular.
        $kinds = for ($at = 16; $at + 16 -le $takes.Length; $at += 32) { [Guid]::new([byte[]]$takes[$at..($at + 15)]).ToString() }
        if (-not ($kinds | Where-Object { $_ -in $sounds })) { continue }
        foreach ($category in $machine.OpenSubKey("$root\Categories").GetSubKeyNames()) {
            $place = "$root\Categories\$category"
            if ($machine.OpenSubKey($place).GetSubKeyNames() -notcontains $id) { continue }
            foreach ($path in $place, "$place\$id") {
                try {
                    $open = $machine.OpenSubKey($path, 'ReadWriteSubTree', 'TakeOwnership')
                    $acl = [Security.AccessControl.RegistrySecurity]::new()
                    $acl.SetOwner($admins)
                    $open.SetAccessControl($acl)
                    $open.Dispose()
                    $open = $machine.OpenSubKey($path, 'ReadWriteSubTree', 'ChangePermissions')
                    $acl = $open.GetAccessControl('Access')
                    $acl.AddAccessRule([Security.AccessControl.RegistryAccessRule]::new($admins, 'FullControl', 'ContainerInherit', 'None', 'Allow'))
                    $open.SetAccessControl($acl)
                    $open.Dispose()
                } catch { "  ${path}: $_" }
            }
            $machine.DeleteSubKeyTree("$place\$id", $false)
            $gone++
            "  without $name ($id), which takes $($kinds -join ', ')"
        }
    }
    if (-not $gone) { "  there was nothing for these sounds" }
}
