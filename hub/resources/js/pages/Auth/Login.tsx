import { Form } from '@inertiajs/react';

import AuthShell, { Field } from '../../components/AuthShell';
import { Button } from '../../components/ui';

export default function Login() {
    return (
        <AuthShell title="Sign in" subtitle="Watch every device and app on your network, live.">
            <Form action="/login" method="post" resetOnError={['password']}>
                {({ errors, processing }) => (
                    <>
                        <Field label="Email" name="email" type="email" autoComplete="username" error={errors.email} />
                        <Field
                            label="Password"
                            name="password"
                            type="password"
                            autoComplete="current-password"
                            error={errors.password}
                        />
                        <label className="mb-6 flex items-center gap-2 text-sm text-soft">
                            <input type="checkbox" name="remember" value="true" className="accent-pulse" /> Keep me
                            signed in
                        </label>
                        <Button
                            type="submit"
                            variant="primary"
                            disabled={processing}
                            className="w-full justify-center py-2"
                        >
                            Sign in
                        </Button>
                    </>
                )}
            </Form>
        </AuthShell>
    );
}
