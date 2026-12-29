# The window of tests/real_desktop.rs for Windows (WinForms).
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$form = New-Object System.Windows.Forms.Form -Property @{ Text = 'Harbour window'; Width = 520; Height = 480; StartPosition = 'Manual'; Left = 60; Top = 60 }
$said = New-Object System.Windows.Forms.Label -Property @{ Text = 'Nothing yet'; Left = 20; Top = 40; Width = 440 }
$name = New-Object System.Windows.Forms.Label -Property @{ Text = 'Vessel'; Left = 20; Top = 76; Width = 60 }
$vessel = New-Object System.Windows.Forms.TextBox -Property @{ Left = 90; Top = 72; Width = 160; AccessibleName = 'Vessel' }
$place = New-Object System.Windows.Forms.Label -Property @{ Text = 'Berth'; Left = 270; Top = 76; Width = 50 }
$berth = New-Object System.Windows.Forms.ComboBox -Property @{ Left = 330; Top = 72; Width = 90; DropDownStyle = 'DropDownList'; AccessibleName = 'Berth' }
[void]$berth.Items.AddRange(@('12', '13', '14')); $berth.SelectedIndex = 0
$night = New-Object System.Windows.Forms.CheckBox -Property @{ Text = 'Overnight'; Left = 20; Top = 108; Width = 120 }
$book = New-Object System.Windows.Forms.Button -Property @{ Text = 'Book'; Left = 150; Top = 106; Width = 90 }
$refund = New-Object System.Windows.Forms.Button -Property @{ Text = 'Refund'; Left = 250; Top = 106; Width = 90; Enabled = $false }
$ships = New-Object System.Windows.Forms.ListBox -Property @{ Left = 20; Top = 146; Width = 300; Height = 130; AccessibleName = 'Ships' }
1..60 | ForEach-Object { [void]$ships.Items.Add("Ship $_") }
$drawn = New-Object System.Windows.Forms.PictureBox -Property @{ Left = 20; Top = 290; Width = 440; Height = 90; BackColor = 'White' }
$drawn.Add_Paint({ $_.Graphics.DrawString('Gusts up to 38 knots', (New-Object System.Drawing.Font('Segoe UI', 13)), [System.Drawing.Brushes]::Black, 24, 30) })
$book.Add_Click({ $said.Text = 'Booked ' + $vessel.Text + ' at ' + $berth.Text + $(if ($night.Checked) { ' overnight' } else { '' }) })
$ships.Add_SelectedIndexChanged({ if ($ships.SelectedItem) { $said.Text = 'Chose ' + $ships.SelectedItem } })
$menu = New-Object System.Windows.Forms.MenuStrip
$tools = New-Object System.Windows.Forms.ToolStripMenuItem 'Tools'
$clear = New-Object System.Windows.Forms.ToolStripMenuItem 'Clear'; $clear.Add_Click({ $said.Text = 'Cleared' })
$print = New-Object System.Windows.Forms.ToolStripMenuItem 'Print'; $print.Add_Click({ $said.Text = 'Printed' })
[void]$tools.DropDownItems.AddRange(@($clear, $print)); [void]$menu.Items.Add($tools)
$form.Controls.AddRange(@($said, $name, $vessel, $place, $berth, $night, $book, $refund, $ships, $drawn, $menu)); $form.MainMenuStrip = $menu
[System.Windows.Forms.Application]::Run($form)
