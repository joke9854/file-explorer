# Another program for the tests of dragging: a small window that gives files and takes them.
# It reads what to do from order.txt in $folder and writes what happened to given.txt and taken.txt.
param($folder)
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$form = [Windows.Forms.Form]@{ Text = 'partner'; TopMost = $true; StartPosition = 'Manual'; FormBorderStyle = 'None' }
$form.Bounds = [Drawing.Rectangle]::new(700, 480, 160, 120)
$form.BackColor = 'DarkGreen'
$form.AllowDrop = $true
$form.Add_DragEnter({ $_.Effect = 'Copy' })
$form.Add_DragOver({ $_.Effect = 'Copy' })
$form.Add_DragDrop({
    @($_.AllowedEffect) + @($_.Data.GetData('FileDrop')) | Set-Content "$folder\taken.txt"
})
$form.Add_MouseDown({
    # The first line is what is allowed, the others are files.
    $order = @(Get-Content "$folder\order.txt")
    $data = [Windows.Forms.DataObject]::new()
    if ($order[0] -eq 'text') { $data.SetText('only words'); $may = 'Copy' } else {
        $files = [Collections.Specialized.StringCollection]::new()
        $files.AddRange([string[]]$order[1..($order.Count - 1)])
        $data.SetFileDropList($files)
        $may = $order[0]
    }
    $result = $form.DoDragDrop($data, [Windows.Forms.DragDropEffects]$may)
    # As programs do that move files by copying them. When they were moved for it, it must not hear 'Move'.
    if ("$result" -eq 'Move') { $order[1..($order.Count - 1)] | Remove-Item -Recurse }
    "$result" | Set-Content "$folder\given.txt"
})
# It was started hidden, for the sake of its console, and that counts for its first window too.
$form.Add_Shown({ $form.Hide(); $form.Show() })
[Windows.Forms.Application]::Run($form)
