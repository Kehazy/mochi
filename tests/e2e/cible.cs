// Petite application pilotée par screen.mjs : un champ, un mot de passe et un bouton qui note le texte reçu.
using System;
using System.Drawing;
using System.IO;
using System.Text;
using System.Windows.Forms;

static class Cible
{
    [STAThread]
    static void Main(string[] args)
    {
        Application.EnableVisualStyles();
        var form = new Form { Text = "Cible MOCHI", Width = 600, Height = 320, StartPosition = FormStartPosition.Manual, Location = new Point(120, 120), AutoScaleMode = AutoScaleMode.None };
        var message = new TextBox { Left = 20, Top = 20, Width = 400, Height = 60, Multiline = true };
        var secret = new TextBox { Left = 20, Top = 110, Width = 400, UseSystemPasswordChar = true };
        var send = new Button { Left = 20, Top = 170, Width = 200, Height = 50, Text = "Envoyer" };
        send.Click += (s, e) => File.AppendAllText(args[0], message.Text.Replace("\r\n", "\n") + "|" + secret.Text + "\n", new UTF8Encoding(false));
        form.Controls.AddRange(new Control[] { message, secret, send });
        Application.Run(form);
    }
}
